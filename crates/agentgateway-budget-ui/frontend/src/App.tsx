import {
  Activity,
  BookOpenText,
  BarChart3,
  CheckCheck,
  ClipboardList,
  LayoutDashboard,
  LogOut,
  Settings2,
  ShieldCheck,
  WalletCards,
  Users,
} from "lucide-react";
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { createBrowserRouter, NavLink, Outlet, RouterProvider, useLocation } from "react-router";
import { api, setDisplayTimezone } from "./api";
import type { User } from "./types";

const SessionContext = createContext<User | null>(null);
export const useSession = () => useContext(SessionContext);

const router = createBrowserRouter([
  {
    path: "/",
    Component: AppShell,
    children: [
      { index: true, lazy: async () => ({ Component: (await import("./pages")).OverviewPage }) },
      {
        path: "overview",
        lazy: async () => ({ Component: (await import("./pages")).OverviewPage }),
      },
      { path: "usage", lazy: async () => ({ Component: (await import("./pages")).UsagePage }) },
      {
        path: "usage/sessions",
        lazy: async () => ({ Component: (await import("./pages")).UsageSessionsPage }),
      },
      {
        path: "team-usage",
        lazy: async () => ({ Component: (await import("./pages")).TeamUsagePage }),
      },
      {
        path: "requests",
        lazy: async () => ({ Component: (await import("./pages")).RequestsPage }),
      },
      {
        path: "approvals",
        lazy: async () => ({ Component: (await import("./pages")).ApprovalsPage }),
      },
      {
        path: "allocations",
        lazy: async () => ({ Component: (await import("./pages")).AllocationsPage }),
      },
      { path: "admin", lazy: async () => ({ Component: (await import("./pages")).AdminPage }) },
      {
        path: "admin/users",
        lazy: async () => ({ Component: (await import("./pages")).AdminUsersPage }),
      },
      {
        path: "admin/groups",
        lazy: async () => ({ Component: (await import("./pages")).AdminGroupsPage }),
      },
      {
        path: "admin/workloads",
        lazy: async () => ({ Component: (await import("./pages")).AdminWorkloadsPage }),
      },
      {
        path: "admin/audit",
        lazy: async () => ({ Component: (await import("./pages")).AuditPage }),
      },
      {
        path: "admin/attribution",
        lazy: async () => ({ Component: (await import("./pages")).AdminAttributionPage }),
      },
      { path: "*", Component: NotFoundPage },
    ],
  },
]);

export default function App() {
  const [user, setUser] = useState<User | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api<User>("/api/me")
      .then((loadedUser) => {
        setDisplayTimezone(loadedUser.timezone);
        setUser(loadedUser);
      })
      .catch((reason: unknown) => {
        if (!(reason instanceof Error && "status" in reason && reason.status === 401)) {
          setError(reason instanceof Error ? reason.message : "Unable to load your account");
        }
      });
  }, []);

  if (error) {
    return (
      <div className="full-state">
        <div className="state-card">
          <span className="state-icon state-icon--error">!</span>
          <h1>We couldn’t load your workspace</h1>
          <p>{error}</p>
          <button className="button button--primary" onClick={() => window.location.reload()}>
            Try again
          </button>
        </div>
      </div>
    );
  }
  if (!user)
    return (
      <div className="full-state">
        <div className="loading-brand">
          <span className="brand-mark">
            <Activity size={20} />
          </span>
          <span>Agentgateway</span>
          <i />
        </div>
      </div>
    );

  return (
    <SessionContext.Provider value={user}>
      <RouterProvider router={router} />
    </SessionContext.Provider>
  );
}

const navItems = [
  { to: "/", label: "Overview", Icon: LayoutDashboard, end: true },
  { to: "/usage", label: "Usage", Icon: BarChart3 },
  { to: "/requests", label: "My requests", Icon: ClipboardList },
];

function AppShell() {
  const user = useSession()!;
  const location = useLocation();
  const showApprovals = user.role === "manager" || user.role === "admin";
  const showAdmin = user.role === "admin";
  const links = [
    ...navItems,
    ...(showApprovals ? [{ to: "/team-usage", label: "Team usage", Icon: Users }] : []),
    ...(showApprovals ? [{ to: "/approvals", label: "Approvals", Icon: CheckCheck }] : []),
    ...(user.role === "manager"
      ? [{ to: "/allocations", label: "Team budget", Icon: WalletCards }]
      : []),
    ...(showAdmin ? [{ to: "/admin", label: "Administration", Icon: Settings2 }] : []),
  ];
  const routeTitles: Record<string, string> = {
    "/usage/sessions": "Sessions",
    "/admin/attribution": "Spend attribution",
    "/admin/users": "People",
    "/admin/groups": "Groups",
    "/admin/workloads": "Agents and applications",
    "/admin/audit": "Audit history",
  };
  const title =
    routeTitles[location.pathname] ??
    links.find((item) => item.to === location.pathname)?.label ??
    "Overview";

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <a className="brand" href="/" aria-label="Agentgateway Budget home">
          <span className="brand-mark">
            <Activity size={20} strokeWidth={2.4} />
          </span>
          <span className="brand-copy">
            <strong>agentgateway</strong>
            <small>budget control</small>
          </span>
        </a>
        <nav className="primary-nav" aria-label="Main navigation">
          {links.map(({ to, label, Icon, end }) => (
            <NavLink
              key={to}
              to={to}
              end={end}
              className={({ isActive }) => `nav-link${isActive ? " is-active" : ""}`}
            >
              <Icon size={18} strokeWidth={1.9} />
              <span>{label}</span>
            </NavLink>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <a className="profile-link" href="/auth/logout">
            <span className="avatar">{initials(user)}</span>
            <span className="profile-copy">
              <strong>{user.display_name || user.email || user.subject}</strong>
              <small>{roleLabel(user.role)}</small>
            </span>
            <LogOut size={16} className="logout-icon" />
          </a>
        </div>
      </aside>
      <div className="content-shell">
        <header className="topbar">
          <div className="breadcrumbs">
            <strong>{title}</strong>
          </div>
          <div className="topbar-right">
            <a
              className="api-docs-link"
              href="/swagger-ui/"
              target="_blank"
              rel="noreferrer"
              aria-label="Open API docs"
            >
              <BookOpenText size={15} /> <span>API docs</span>
            </a>
            <span className="topbar-avatar">{initials(user)}</span>
          </div>
        </header>
        <main className="page-content">
          <Outlet />
        </main>
        <nav className="mobile-nav" aria-label="Mobile navigation">
          {links.map(({ to, label, Icon, end }) => (
            <NavLink
              key={to}
              to={to}
              end={end}
              className={({ isActive }) => `mobile-nav-link${isActive ? " is-active" : ""}`}
            >
              <Icon size={19} />
              <span>{label}</span>
            </NavLink>
          ))}
        </nav>
      </div>
    </div>
  );
}

function NotFoundPage() {
  return (
    <div className="empty-route">
      <span className="empty-route-icon">
        <WalletCards />
      </span>
      <h1>Page not found</h1>
      <p>That page isn’t part of your budget workspace.</p>
      <NavLink className="button button--primary" to="/">
        Back to overview
      </NavLink>
    </div>
  );
}

export function RoleGuard({ allow, children }: { allow: User["role"][]; children: ReactNode }) {
  const user = useSession()!;
  if (!allow.includes(user.role))
    return (
      <div className="empty-route">
        <span className="empty-route-icon">
          <ShieldCheck />
        </span>
        <h1>This page isn’t available</h1>
        <p>Your account doesn’t have access to this workspace area.</p>
        <NavLink className="button button--primary" to="/">
          Back to overview
        </NavLink>
      </div>
    );
  return children;
}

export function PageHeading({
  title,
  description,
  right,
}: {
  title: string;
  description: string;
  right?: ReactNode;
}) {
  return (
    <div className="page-heading">
      <div>
        <h1>{title}</h1>
        <p>{description}</p>
      </div>
      {right && <div className="heading-actions">{right}</div>}
    </div>
  );
}

export function SectionHeading({
  title,
  detail,
  action,
}: {
  title: string;
  detail?: string;
  action?: ReactNode;
}) {
  return (
    <div className="section-heading">
      <div>
        <h2>{title}</h2>
        {detail && <p>{detail}</p>}
      </div>
      {action}
    </div>
  );
}

export function LoadingBlock({ label = "Loading your data…" }: { label?: string }) {
  return (
    <div className="loading-block">
      <span className="spinner" />
      {label}
    </div>
  );
}

export function ErrorBlock({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <div className="inline-error">
      <span>{message}</span>
      {onRetry && (
        <button className="text-button" onClick={onRetry}>
          Retry
        </button>
      )}
    </div>
  );
}

export function EmptyBlock({
  title,
  detail,
  Icon = Activity,
}: {
  title: string;
  detail: string;
  Icon?: typeof Activity;
}) {
  return (
    <div className="empty-block">
      <span className="empty-block-icon">
        <Icon size={20} />
      </span>
      <strong>{title}</strong>
      <p>{detail}</p>
    </div>
  );
}

export function initials(user: Pick<User, "display_name" | "email" | "subject">): string {
  const name = user.display_name || user.email || user.subject;
  return (
    name
      .split(/[\s@.\-_]+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((part) => part[0]?.toUpperCase())
      .join("") || "U"
  );
}

function roleLabel(role: User["role"]): string {
  return role === "admin" ? "Administrator" : role === "manager" ? "Manager" : "Member";
}
