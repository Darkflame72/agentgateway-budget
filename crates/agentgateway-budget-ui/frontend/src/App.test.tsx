import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";

const member = {
  identity_type: "human",
  subject: "demo-user-001",
  email: "demo@example.test",
  display_name: "Demo User",
  role: "member",
  group_id: null,
  baseline_minor: 5000,
};

function response(data: unknown) {
  return new Response(JSON.stringify(data), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  });
}

describe("workspace navigation", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const path = String(input);
        if (path === "/api/me") return response(member);
        if (path.startsWith("/api/users/demo-user-001/usage")) return response([]);
        if (path === "/api/budget")
          return response({
            currency: "USD",
            month: "2026-12-01",
            user_limit_minor: 5000,
            user_spent_minor: 0,
            group_limit_minor: null,
            group_spent_minor: null,
          });
        if (path.startsWith("/api/usage/summary"))
          return response({
            start: "2026-11-14",
            end: "2026-12-14",
            currency: "USD",
            spent_minor: 0,
            event_count: 0,
            user_count: 1,
            harness_count: 0,
            model_count: 0,
            input_tokens: 0,
            output_tokens: 0,
            cached_input_tokens: 0,
            cache_write_input_tokens: 0,
          });
        if (path.startsWith("/api/usage/timeseries")) return response([]);
        if (path.startsWith("/api/usage/models")) return response({ items: [] });
        if (path === "/api/budget-requests") return response([]);
        return response({ error: "Not found" });
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows only member navigation and a useful empty usage state", async () => {
    render(<App />);

    expect(await screen.findByRole("heading", { name: "Overview" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Main navigation" })).toHaveTextContent(
      "Overview",
    );
    expect(screen.getByRole("navigation", { name: "Main navigation" })).toHaveTextContent(
      "My requests",
    );
    expect(screen.getByRole("navigation", { name: "Main navigation" })).toHaveTextContent(
      "My Usage",
    );
    expect(screen.queryByRole("link", { name: "Approvals" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Administration" })).not.toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Workspace" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("My top models")).toBeInTheDocument());
  });

  it("keeps the manager's own activity separate from team usage and allocations", async () => {
    const original = fetch;
    const get = vi.fn(async (input: RequestInfo | URL) => {
      const path = String(input);
      if (path === "/api/me") return response({ ...member, role: "manager", group_id: "team-1" });
      if (path === "/api/budget")
        return response({
          currency: "USD",
          user_spent_minor: 123,
          user_limit_minor: 5000,
          group_spent_minor: 98765,
          group_limit_minor: 100000,
        });
      if (path.startsWith("/api/users/demo-user-001/usage"))
        return response([
          {
            day: "2026-01-01",
            provider: "demo",
            model: "my-model",
            harness: "browser",
            event_count: 17,
            input_tokens: 25,
            output_tokens: 8,
            spent_minor: 123,
            cached_input_tokens: 0,
            cache_write_input_tokens: 0,
          },
        ]);
      if (path.startsWith("/api/usage/identities"))
        return response({ items: [], offset: 0, limit: 100, has_more: false });
      if (path === "/api/groups/team-1/allocations")
        return response({ name: "Design", monthly_cap_minor: 100000, members: [] });
      return original(input);
    });
    vi.stubGlobal("fetch", get);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText("my-model");
    expect(screen.getByText("17")).toBeInTheDocument();
    expect(screen.queryByText(/987\.65/)).not.toBeInTheDocument();
    expect(get.mock.calls.some(([path]) => String(path).startsWith("/api/usage/"))).toBe(false);
    expect(screen.queryByRole("link", { name: "Approvals" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("link", { name: "Team" }));
    await screen.findByRole("heading", { name: "Team usage" });
    expect(screen.queryByText("Personal spend")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "My requests" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Administration" })).not.toBeInTheDocument();
    const nav = within(screen.getByRole("navigation", { name: "Main navigation" }));
    await user.click(nav.getByRole("link", { name: "Team budget" }));
    expect(await screen.findByText(/987\.65/)).toBeInTheDocument();
    await user.click(screen.getByRole("link", { name: "Personal" }));
    await screen.findByRole("heading", { name: "Overview" });
  });

  it("opens a sub-cent application breakdown for the selected team period", async () => {
    const original = fetch;
    const row = {
      identity_type: "application",
      identity: "agentgateway/llm",
      name: "LLM traffic",
      event_count: 2,
      input_tokens: 32,
      output_tokens: 9,
      spent_minor: 0.00372,
    };
    const requests: URL[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input), window.location.origin);
        requests.push(url);
        if (url.pathname === "/api/me") return response({ ...member, role: "admin" });
        if (url.pathname === "/api/usage/identities")
          return response({
            items: url.searchParams.get("identity_type") === "application" ? [row] : [],
            offset: 0,
            limit: 100,
            has_more: false,
          });
        if (url.pathname === "/api/workload-identities/agentgateway%2Fllm/usage")
          return response([
            {
              ...row,
              provider: "demo",
              model: "sample-model",
              day: "2026-01-01",
              harness: "gateway",
              cached_input_tokens: 0,
              cache_write_input_tokens: 0,
            },
          ]);
        if (url.pathname === "/api/usage/sessions")
          return response([
            { ...row, session_id: null, first_seen: "2026-01-01", last_seen: "2026-01-01" },
          ]);
        return original(input);
      }),
    );
    const user = userEvent.setup();
    render(<App />);
    const nav = within(await screen.findByRole("navigation", { name: "Main navigation" }));
    expect(screen.queryByText("Organization request cost")).not.toBeInTheDocument();
    await user.click(screen.getByRole("link", { name: "Organization" }));
    expect(await screen.findByRole("heading", { name: "Organization usage" })).toBeInTheDocument();
    expect(nav.queryByRole("link", { name: "My Usage" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("tab", { name: "Applications" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Date range" }), "7");
    const link = await screen.findByRole("link", { name: "View spend breakdown for LLM traffic" });
    expect(link.closest("tr")).toHaveTextContent("0.000037");
    await user.click(link);
    expect(await screen.findByRole("button", { name: "sample-model" })).toBeInTheDocument();
    expect(await screen.findByText("No session ID")).toBeInTheDocument();
    const list = requests.filter((url) => url.pathname === "/api/usage/identities").at(-1)!;
    const details = requests.filter(
      (url) =>
        url.pathname.includes("agentgateway%2Fllm") || url.pathname === "/api/usage/sessions",
    );
    expect(details).toHaveLength(2);
    for (const url of details) {
      expect(url.searchParams.get("start")).toBe(list.searchParams.get("start"));
      expect(url.searchParams.get("end")).toBe(list.searchParams.get("end"));
    }
    expect(screen.getByRole("link", { name: "Organization" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    await user.click(screen.getByRole("link", { name: "Personal" }));
    await user.click(nav.getByRole("link", { name: "My Usage" }));
    expect(await screen.findByRole("heading", { name: "My Usage" })).toBeInTheDocument();
    await user.click(nav.getByRole("link", { name: "Overview" }));
    await screen.findByRole("heading", { name: "Overview" });
  });

  it("makes large people and group directories searchable and paginated", async () => {
    const groups = Array.from({ length: 12 }, (_, index) => ({
      id: `group-${index}`,
      name: `Group ${String(index + 1).padStart(2, "0")}`,
      monthly_cap_minor: 100000,
    }));
    const users = Array.from({ length: 27 }, (_, index) => ({
      ...member,
      subject: `person-${String(index + 1).padStart(2, "0")}`,
      email: `person-${String(index + 1).padStart(2, "0")}@example.test`,
      display_name: `Person ${String(index + 1).padStart(2, "0")}`,
      group_id: `group-${index % groups.length}`,
      role: index === 0 ? "manager" : "member",
    }));
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const path = String(input);
        if (path === "/api/me") return response({ ...member, role: "admin" });
        if (path.startsWith("/api/users/demo-user-001/usage")) return response([]);
        if (path.startsWith("/api/usage/identities"))
          return response({ items: [], limit: 100, offset: 0, has_more: false });
        if (path === "/api/groups") return response(groups);
        if (path === "/api/users") return response(users);
        if (path.startsWith("/api/workload-identities"))
          return response({
            items: [
              {
                identity: "agentgateway/llm",
                name: "LLM traffic",
                identity_type: "application",
                baseline_minor: 0,
                active: true,
              },
            ],
            limit: 25,
            offset: 0,
            total: 1,
            has_more: false,
            group_counts: [],
          });
        if (path === "/api/budget")
          return response({
            currency: "USD",
            month: "2026-12-01",
            user_limit_minor: 5000,
            user_spent_minor: 0,
            group_limit_minor: null,
            group_spent_minor: null,
          });
        if (path.startsWith("/api/usage/summary"))
          return response({
            start: "2026-11-14",
            end: "2026-12-14",
            currency: "USD",
            spent_minor: 0,
            event_count: 0,
            user_count: 1,
            harness_count: 0,
            model_count: 0,
            input_tokens: 0,
            output_tokens: 0,
            cached_input_tokens: 0,
            cache_write_input_tokens: 0,
          });
        if (path.startsWith("/api/usage/timeseries")) return response([]);
        if (path.startsWith("/api/usage/models")) return response({ items: [] });
        if (path === "/api/budget-requests") return response([]);
        return response({ error: "Not found" });
      }),
    );

    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Overview" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Administration" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("link", { name: "Organization" }));
    expect(await screen.findByText("Organization request cost")).toBeInTheDocument();
    await user.click(
      within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("link", {
        name: "Administration",
      }),
    );

    expect(await screen.findByRole("heading", { name: "Administration" })).toBeInTheDocument();
    const adminNav = screen.getByRole("navigation", { name: "Administration navigation" });
    expect(within(adminNav).getByRole("link", { name: "People" })).toHaveAttribute(
      "href",
      "/admin/users",
    );
    expect(within(adminNav).getByRole("link", { name: "Groups" })).toHaveAttribute(
      "href",
      "/admin/groups",
    );
    expect(within(adminNav).getByRole("link", { name: "Agents and apps" })).toHaveAttribute(
      "href",
      "/admin/workloads",
    );
    await user.click(within(adminNav).getByRole("link", { name: "People" }));
    expect(await screen.findByRole("heading", { name: "People" })).toBeInTheDocument();
    expect(await screen.findByText("Showing 1–25 of 27")).toBeInTheDocument();
    const peopleSearch = screen.getByRole("searchbox", { name: /search people/i });
    await user.type(peopleSearch, "person 27");
    expect(await screen.findByText("person-27@example.test")).toBeInTheDocument();
    expect(screen.getByText("Showing 1–1 of 1")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /api docs/i })).toHaveAttribute("href", "/swagger-ui/");

    await user.click(
      within(screen.getByRole("navigation", { name: "Administration navigation" })).getByRole(
        "link",
        { name: "Groups" },
      ),
    );
    expect(await screen.findByRole("heading", { name: "Groups", level: 1 })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Create a group" })).toBeInTheDocument();
    expect(screen.getByText("Showing 1–10 of 12")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Assign a person" })).toBeInTheDocument();
    await user.click(
      within(screen.getByRole("navigation", { name: "Administration navigation" })).getByRole(
        "link",
        { name: "Agents and apps" },
      ),
    );
    expect(
      await screen.findByRole("heading", { name: "Register an agent or application" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("No budget for this app")).toBeInTheDocument();
    expect(screen.getByRole("spinbutton", { name: "Monthly budget for LLM traffic" })).toHaveValue(
      null,
    );
    expect(
      screen.getByRole("heading", { name: "Agents and applications", level: 1 }),
    ).toBeInTheDocument();
  });
});
