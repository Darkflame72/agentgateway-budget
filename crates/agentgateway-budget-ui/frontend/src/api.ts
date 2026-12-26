export interface ApiError extends Error {
  status?: number;
}

let displayTimezone: string | undefined;
let authRedirectStarted = false;
export function setDisplayTimezone(timezone?: string) {
  displayTimezone = timezone;
}
export function getDisplayTimezone() {
  return displayTimezone;
}

export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const response = await fetch(path, {
    credentials: "same-origin",
    ...init,
    headers: {
      ...(init.body ? { "Content-Type": "application/json" } : {}),
      ...init.headers,
    },
  });

  if (response.status === 401 && !authRedirectStarted) {
    authRedirectStarted = true;
    window.location.assign("/auth/login");
  }

  const data: unknown = await response.json().catch(() => ({}));
  if (!response.ok) {
    const message =
      typeof data === "object" && data !== null && "error" in data
        ? String(data.error)
        : response.statusText || "Request failed";
    const error = new Error(message) as ApiError;
    error.status = response.status;
    throw error;
  }
  return data as T;
}

export function jsonBody(value: unknown): RequestInit {
  return { method: "POST", body: JSON.stringify(value) };
}

export function dateWindow(days: number | "month"): { start: string; end: string } {
  const end = new Date();
  const start =
    days === "month"
      ? new Date(end.getFullYear(), end.getMonth(), 1)
      : new Date(end.getTime() - days * 24 * 60 * 60 * 1000);
  return { start: start.toISOString(), end: end.toISOString() };
}

export function withRange(path: string, days: number | "month", extra = ""): string {
  const { start, end } = dateWindow(days);
  const params = new URLSearchParams({ start, end });
  if (extra) {
    const additional = new URLSearchParams(extra);
    additional.forEach((value, key) => params.set(key, value));
  }
  return `${path}?${params.toString()}`;
}

export function formatMinor(value: number, currency: string): string {
  const amount = value / 100;
  // Preserve sub-cent spend in tables/cards instead of making non-zero values look free.
  const digits = amount !== 0 && Math.abs(amount) < 0.01 ? 11 : 2;
  try {
    return new Intl.NumberFormat(undefined, {
      style: "currency",
      currency,
      currencyDisplay: "code",
      minimumFractionDigits: 2,
      maximumFractionDigits: digits,
    }).format(amount);
  } catch {
    return `${amount.toFixed(digits)} ${currency}`;
  }
}

export function formatCount(value: number): string {
  return new Intl.NumberFormat(undefined, {
    notation: value >= 1_000_000 ? "compact" : "standard",
    maximumFractionDigits: 1,
  }).format(value);
}

export function displayName(user: {
  display_name?: string | null;
  email?: string | null;
  subject?: string;
}): string {
  return user.display_name || user.email || user.subject || "Unknown user";
}
