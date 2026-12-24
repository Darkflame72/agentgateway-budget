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
    expect(screen.queryByRole("link", { name: "Approvals" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Administration" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("No usage recorded yet")).toBeInTheDocument());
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
        if (path === "/api/groups") return response(groups);
        if (path === "/api/users") return response(users);
        if (path.startsWith("/api/workload-identities"))
          return response({
            items: [],
            limit: 25,
            offset: 0,
            total: 0,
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
    expect(
      screen.getByRole("heading", { name: "Agents and applications", level: 1 }),
    ).toBeInTheDocument();
  });
});
