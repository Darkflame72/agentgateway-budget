#!/usr/local/bin/python
"""Tiny local OIDC provider for the Agentgateway Budget Manager demo."""

import base64
import hashlib
import hmac
import html
import json
import os
import secrets
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlencode, urlparse


ISSUER = os.environ.get("MOCK_OIDC_ISSUER", "http://mock-oidc:9000")
PUBLIC_URL = os.environ.get("MOCK_OIDC_PUBLIC_URL", "http://localhost:9000")
CLIENT_ID = os.environ.get("MOCK_OIDC_CLIENT_ID", "agentgateway-budget")
CLIENT_SECRET = os.environ.get("MOCK_OIDC_CLIENT_SECRET", "local-mock-secret")
SIGNING_KEY = b"local-only-mock-oidc-signing-key"
SUBJECT = "demo-user-001"
AUTH_CODES = {}


def b64url(value):
    return base64.urlsafe_b64encode(value).rstrip(b"=").decode("ascii")


def encode_json(value):
    return b64url(json.dumps(value, separators=(",", ":")).encode())


class Handler(BaseHTTPRequestHandler):
    def send_json(self, value, status=200):
        body = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def send_html(self, value, status=200):
        body = value.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)

        if parsed.path == "/.well-known/openid-configuration":
            return self.send_json({
                "issuer": ISSUER,
                "authorization_endpoint": f"{PUBLIC_URL}/authorize",
                "token_endpoint": f"{ISSUER}/token",
                "userinfo_endpoint": f"{ISSUER}/userinfo",
                "jwks_uri": f"{ISSUER}/jwks",
                "response_types_supported": ["code"],
                "subject_types_supported": ["public"],
                "id_token_signing_alg_values_supported": ["HS256"],
                "token_endpoint_auth_methods_supported": ["client_secret_basic"],
            })

        if parsed.path == "/jwks":
            return self.send_json({"keys": [{
                "kty": "oct",
                "use": "sig",
                "kid": "mock-key",
                "alg": "HS256",
                "k": b64url(SIGNING_KEY),
            }]})

        if parsed.path == "/authorize":
            required = ("client_id", "redirect_uri", "state", "nonce", "code_challenge")
            if any(not query.get(key) for key in required):
                return self.send_html("<h1>Invalid authorization request</h1>", 400)
            params = {key: query[key][0] for key in required}
            params["code_challenge_method"] = query.get("code_challenge_method", [""])[0]
            continue_url = "/continue?" + urlencode(params)
            return self.send_html(
                "<!doctype html><html><meta name='viewport' content='width=device-width'>"
                "<title>Local mock sign in</title><body style='font:16px sans-serif;"
                "max-width:36rem;margin:12vh auto;padding:1rem'>"
                "<h1>Local mock identity provider</h1>"
                "<p>This development provider will sign you in as <b>Demo User</b> "
                "(demo-user-001).</p>"
                f"<p><a style='display:inline-block;padding:.7rem 1rem;background:#315efb;"
                f"color:white;border-radius:.5rem;text-decoration:none' href='{html.escape(continue_url, quote=True)}'>"
                "Continue as Demo User</a></p></body></html>"
            )

        if parsed.path == "/continue":
            code = secrets.token_urlsafe(24)
            AUTH_CODES[code] = {
                "redirect_uri": query.get("redirect_uri", [""])[0],
                "client_id": query.get("client_id", [""])[0],
                "nonce": query.get("nonce", [""])[0],
                "challenge": query.get("code_challenge", [""])[0],
                "challenge_method": query.get("code_challenge_method", [""])[0],
                "created": time.time(),
            }
            location = AUTH_CODES[code]["redirect_uri"] + "?" + urlencode({
                "code": code,
                "state": query.get("state", [""])[0],
            })
            self.send_response(302)
            self.send_header("Location", location)
            self.end_headers()
            return

        if parsed.path == "/userinfo":
            if self.headers.get("Authorization") != "Bearer mock-access-token":
                return self.send_json({"error": "invalid_token"}, 401)
            return self.send_json({
                "sub": SUBJECT,
                "name": "Demo User",
                "email": "demo@example.test",
            })

        self.send_json({"error": "not_found"}, 404)

    def do_POST(self):
        if urlparse(self.path).path != "/token":
            return self.send_json({"error": "not_found"}, 404)

        auth = self.headers.get("Authorization", "")
        try:
            credentials = base64.b64decode(auth.removeprefix("Basic ")).decode()
            client_id, client_secret = credentials.split(":", 1)
        except (ValueError, UnicodeDecodeError):
            return self.send_json({"error": "invalid_client"}, 401)
        if client_id != CLIENT_ID or client_secret != CLIENT_SECRET:
            return self.send_json({"error": "invalid_client"}, 401)

        length = int(self.headers.get("Content-Length", "0"))
        form = parse_qs(self.rfile.read(length).decode())
        code = form.get("code", [""])[0]
        verifier = form.get("code_verifier", [""])[0]
        grant = AUTH_CODES.pop(code, None)
        if not grant or grant["created"] < time.time() - 300:
            return self.send_json({"error": "invalid_grant"}, 400)

        expected = b64url(hashlib.sha256(verifier.encode()).digest())
        if (
            form.get("grant_type", [""])[0] != "authorization_code"
            or form.get("redirect_uri", [""])[0] != grant["redirect_uri"]
            or grant["client_id"] != client_id
            or grant["challenge_method"] != "S256"
            or not hmac.compare_digest(expected, grant["challenge"])
        ):
            return self.send_json({"error": "invalid_grant"}, 400)

        now = int(time.time())
        header = {"alg": "HS256", "typ": "JWT", "kid": "mock-key"}
        claims = {
            "iss": ISSUER,
            "sub": SUBJECT,
            "aud": client_id,
            "iat": now,
            "exp": now + 300,
            "nonce": grant["nonce"],
        }
        message = f"{encode_json(header)}.{encode_json(claims)}"
        signature = b64url(hmac.new(SIGNING_KEY, message.encode(), hashlib.sha256).digest())
        return self.send_json({
            "access_token": "mock-access-token",
            "token_type": "Bearer",
            "expires_in": 300,
            "id_token": f"{message}.{signature}",
        })

    def log_message(self, fmt, *args):
        print("mock-oidc: " + (fmt % args), flush=True)


ThreadingHTTPServer(("0.0.0.0", 9000), Handler).serve_forever()
