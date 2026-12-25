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
import {
  createBrowserRouter,
  Link,
  NavLink,
  Outlet,
  RouterProvider,
  useMatches,
} from "react-router";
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
        path: "requests",
        lazy: async () => ({ Component: (await import("./pages")).RequestsPage }),
      },
      {
        id: "managed",
        children: [
          {
            path: "usage/sessions",
            lazy: async () => ({ Component: (await import("./pages")).UsageSessionsPage }),
          },
          {
            path: "team-usage",
            lazy: async () => ({ Component: (await import("./pages")).TeamUsagePage }),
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
        ],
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
  { to: "/usage", label: "My Usage", Icon: BarChart3, end: true },
  { to: "/requests", label: "My requests", Icon: ClipboardList },
];

function AppShell() {
  const user = useSession()!;
  const matches = useMatches();
  const canManage = user.role === "manager" || user.role === "admin";
  const managed = canManage && matches.some((match) => match.id === "managed");
  const scope = user.role === "admin" ? "Organization" : "Team";
  const home = managed ? "/team-usage" : "/";
  const links = managed
    ? [
        { to: "/team-usage", label: `${scope} usage`, Icon: Users, end: true },
        { to: "/approvals", label: "Approvals", Icon: CheckCheck, end: true },
        user.role === "manager"
          ? { to: "/allocations", label: "Team budget", Icon: WalletCards, end: true }
          : { to: "/admin", label: "Administration", Icon: Settings2, end: false },
      ]
    : navItems;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <Link className="brand" to={home} aria-label="Agentgateway Budget home">
          <span className="brand-mark">
            <Activity size={20} strokeWidth={2.4} />
          </span>
          <span className="brand-copy">
            <strong>agentgateway</strong>
            <small>budget control</small>
          </span>
        </Link>
        <div className="nav-scope">{managed ? scope : "Personal"}</div>
        <nav className="primary-nav" aria-label="Main navigation">
          {links.map(({ to, label, Icon, end }) => (
            <NavLink
              key={to}
              to={to}
              end={end}
              aria-label={label}
              title={label}
              className={({ isActive }) => `nav-link${isActive ? " is-active" : ""}`}
            >
              <Icon size={18} strokeWidth={1.9} />
              <span>{label}</span>
            </NavLink>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <a className="profile-link" aria-label="Sign out" href="/auth/logout">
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
          {canManage ? (
            <nav className="workspace-switch" aria-label="Workspace">
              <Link to="/" aria-current={!managed ? "true" : undefined}>
                Personal
              </Link>
              <Link to="/team-usage" aria-current={managed ? "true" : undefined}>
                {scope}
              </Link>
            </nav>
          ) : (
            <strong className="personal-workspace">Personal</strong>
          )}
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
        <main key={home} className="page-content">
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
