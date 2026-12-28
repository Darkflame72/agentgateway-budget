import {
  Activity,
  ArrowUpRight,
  BadgeCheck,
  Banknote,
  BarChart3,
  Bot,
  Building2,
  CalendarDays,
  Check,
  ChevronDown,
  ClipboardList,
  Clock3,
  Layers3,
  Search,
  Plus,
  ShieldCheck,
  Sparkles,
  Users,
  WalletCards,
  X,
  type LucideIcon,
} from "lucide-react";
import { useMemo, useState, type FormEvent, type ReactNode } from "react";
import { Link, NavLink, useSearchParams } from "react-router";
import {
  Area,
  AreaChart,
  CartesianGrid,
  Cell,
  Line,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { api, dateWindow, formatCount, formatMinor, getDisplayTimezone, withRange } from "./api";
import {
  EmptyBlock,
  ErrorBlock,
  LoadingBlock,
  PageHeading,
  RoleGuard,
  SectionHeading,
  useSession,
} from "./App";
import { useRemote } from "./useRemote";
import type {
  Budget,
  BudgetRequest,
  DailyUsage,
  Group,
  ManagedUser,
  ModelUsage,
  UsageBucket,
  UsageSummary,
  UserUsage,
  WorkloadIdentityDirectory,
  WorkloadIdentity,
} from "./types";

const rangeOptions = ["month", 7, 30, 90] as const;
type UsagePeriod = (typeof rangeOptions)[number];

function usagePeriod(value: string | null): UsagePeriod {
  return rangeOptions.find((period) => String(period) === value) ?? "month";
}

function personalTotals(usageRows: DailyUsage[]) {
  return usageRows.reduce(
    (acc, row) => ({
      spent_minor: acc.spent_minor + row.spent_minor,
      event_count: acc.event_count + row.event_count,
      input_tokens: acc.input_tokens + row.input_tokens,
      output_tokens: acc.output_tokens + row.output_tokens,
    }),
    { spent_minor: 0, event_count: 0, input_tokens: 0, output_tokens: 0 },
  );
}

export function OverviewPage() {
  const user = useSession()!;
  const seriesPath = useMemo(
    () => withRange(`/api/users/${encodeURIComponent(user.subject)}/usage`, "month"),
    [user.subject],
  );
  const budget = useRemote<Budget>("/api/budget");
  const series = useRemote<DailyUsage[]>(seriesPath);
  const totals = personalTotals(series.data ?? []);
  const requests = useRemote<BudgetRequest[]>("/api/budget-requests");
  const daily = useMemo(() => aggregateDays(series.data ?? []), [series.data]);
  const models = useMemo(() => aggregateModels(series.data ?? []), [series.data]);
  const currency = budget.data?.currency ?? "USD";
  const pendingCount = (requests.data ?? []).filter(
    (request) => request.status === "pending",
  ).length;
  return (
    <>
      <PageHeading
        title="Overview"
        description={`Monthly budget and usage for ${user.email || user.display_name || user.subject}.`}
        right={
          <Link className="button button--quiet" to="/usage?days=month">
            <BarChart3 size={16} /> My Usage <ArrowUpRight size={15} />
          </Link>
        }
      />
      <section className="overview-top-grid" aria-label="Budget and usage summary">
        <BudgetCard
          budget={budget.data}
          loading={budget.loading}
          error={budget.error}
          currency={currency}
        />
        <div className="stat-stack">
          <StatCard
            Icon={Activity}
            label="My AI requests"
            value={series.data ? formatCount(totals.event_count) : "—"}
            detail="Completed this month"
            tone="blue"
            loading={series.loading}
            error={series.error}
          />
          <StatCard
            Icon={Layers3}
            label="My tokens"
            value={series.data ? formatCount(totals.input_tokens + totals.output_tokens) : "—"}
            detail={`${formatCount(totals.input_tokens)} in · ${formatCount(totals.output_tokens)} out`}
            tone="mint"
            loading={series.loading}
            error={series.error}
          />
        </div>
        <div className="stat-stack">
          <StatCard
            Icon={Bot}
            label="My models"
            value={series.data ? formatCount(models.length) : "—"}
            detail="Distinct models this month"
            tone="violet"
            loading={series.loading}
            error={series.error}
          />
          <StatCard
            Icon={pendingCount > 0 ? Clock3 : BadgeCheck}
            label="My budget requests"
            value={requests.data ? formatCount(requests.data.length) : "—"}
            detail={
              pendingCount > 0
                ? `${pendingCount} awaiting a decision`
                : "Request history and decisions"
            }
            tone={pendingCount > 0 ? "amber" : "slate"}
            loading={requests.loading}
            error={requests.error}
          />
        </div>
      </section>

      <section className="content-grid overview-charts">
        <Panel className="trend-panel">
          <SectionHeading
            title="My monthly spend"
            detail="Personal request cost, budget limit and month-end estimate"
            action={
              <Link className="inline-link" to="/usage">
                Explore usage <ArrowUpRight size={14} />
              </Link>
            }
          />
          {series.loading ? (
            <LoadingBlock label="Loading usage trend…" />
          ) : series.error ? (
            <ErrorBlock message={series.error} onRetry={series.refresh} />
          ) : budget.data ? (
            <BudgetTrajectory
              data={daily}
              limit={budget.data?.user_limit_minor ?? 0}
              currency={currency}
              month={budget.data?.month}
            />
          ) : (
            <EmptyBlock
              title="No usage recorded yet"
              detail="Usage will appear here after your first completed request."
            />
          )}
        </Panel>
        <Panel className="model-panel">
          <SectionHeading
            title="My top models"
            detail="Personal spend by provider and model this month"
            action={
              <Link className="icon-link" aria-label="View all usage" to="/usage">
                <ArrowUpRight size={16} />
              </Link>
            }
          />
          {series.loading ? (
            <LoadingBlock label="Loading models…" />
          ) : series.error ? (
            <ErrorBlock message={series.error} onRetry={series.refresh} />
          ) : models.length ? (
            <div className="mini-model-list">
              {models.slice(0, 4).map((item, index) => (
                <Link
                  className="mini-model-row"
                  key={`${item.provider}-${item.model}`}
                  to={`/usage?${new URLSearchParams({ provider: item.provider, model: item.model }).toString()}`}
                  aria-label={`View ${item.provider} ${item.model} usage breakdown`}
                >
                  <span className={`model-dot model-dot--${index % 5}`} />
                  <span className="mini-model-name">
                    <strong>{item.model}</strong>
                    <small>
                      {item.provider} · {formatCount(item.event_count)} requests
                    </small>
                  </span>
                  <span className="mini-model-spend">
                    {formatMinor(item.spent_minor, currency)}
                  </span>
                </Link>
              ))}
            </div>
          ) : (
            <EmptyBlock
              title="No model usage yet"
              detail="Your model breakdown will show here."
              Icon={Bot}
            />
          )}
        </Panel>
      </section>

      <Panel className="recent-panel">
        <SectionHeading
          title="My recent budget requests"
          detail="Keep track of changes to your monthly budget"
          action={
            <Link className="inline-link" to="/requests">
              View all requests <ArrowUpRight size={14} />
            </Link>
          }
        />
        {requests.loading ? (
          <LoadingBlock label="Loading requests…" />
        ) : requests.error ? (
          <ErrorBlock message={requests.error} onRetry={requests.refresh} />
        ) : requests.data?.length ? (
          <RequestTable requests={requests.data.slice(0, 4)} currency={currency} />
        ) : (
          <div className="empty-inline">
            <span className="empty-block-icon">
              <Sparkles size={18} />
            </span>
            <div>
              <strong>No requests yet</strong>
              <p>Ask for a temporary increase or a new recurring limit.</p>
            </div>
            <Link className="button button--secondary button--small" to="/requests">
              Make a request <ArrowUpRight size={14} />
            </Link>
          </div>
        )}
      </Panel>
    </>
  );
}

type TeamAllocations = {
  id: string;
  name: string;
  monthly_cap_minor: number;
  allocated_minor: number;
  members: {
    subject: string;
    email: string | null;
    display_name: string | null;
    baseline_minor: number;
    allocated_minor: number | null;
  }[];
};

export function AllocationsPage() {
  const user = useSession()!;
  const team = useRemote<TeamAllocations>(
    user.group_id ? `/api/groups/${encodeURIComponent(user.group_id)}/allocations` : "",
  );
  const budget = useRemote<Budget>("/api/budget");
  const currency = budget.data?.currency ?? "USD";
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const members = team.data?.members ?? [];
  const effective = (member: TeamAllocations["members"][number]) =>
    member.allocated_minor ?? member.baseline_minor;
  const allocated = members.reduce((sum, member) => sum + effective(member), 0);
  async function save(member: TeamAllocations["members"][number]) {
    const amount = Math.round(Number(drafts[member.subject]) * 100);
    if (!Number.isFinite(amount) || amount < 0) return;
    setBusy(member.subject);
    setMessage(null);
    try {
      await api(
        `/api/groups/${encodeURIComponent(team.data!.id)}/allocations/${encodeURIComponent(member.subject)}`,
        { method: "PUT", body: JSON.stringify({ monthly_cap_minor: amount }) },
      );
      setDrafts((current) => {
        const next = { ...current };
        delete next[member.subject];
        return next;
      });
      setMessage("Allocation saved.");
      team.refresh();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : "Could not save allocation.");
    } finally {
      setBusy(null);
    }
  }
  return (
    <RoleGuard allow={["manager"]}>
      <PageHeading
        title="Team budget"
        description="Distribute the monthly team budget across your people."
      />
      {team.loading ? (
        <LoadingBlock label="Loading team budget…" />
      ) : team.error ? (
        <ErrorBlock message={team.error} onRetry={team.refresh} />
      ) : team.data ? (
        <>
          <Panel>
            <SectionHeading
              title={team.data.name}
              detail="The administrator sets this team budget. Your allocations must fit inside it."
            />
            <dl className="team-budget-totals">
              <div>
                <dt>Monthly team limit</dt>
                <dd>{formatMinor(team.data.monthly_cap_minor, currency)}</dd>
              </div>
              <div>
                <dt>Allocated to people</dt>
                <dd>{formatMinor(allocated, currency)}</dd>
              </div>
              <div>
                <dt>Team spend this month</dt>
                <dd>
                  {budget.data?.group_spent_minor != null
                    ? formatMinor(budget.data.group_spent_minor, currency)
                    : "—"}
                </dd>
              </div>
            </dl>
            <div className="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th>Person</th>
                    <th>Current allocation</th>
                    <th>New monthly allocation</th>
                    <th></th>
                  </tr>
                </thead>
                <tbody>
                  {members.map((member) => {
                    const value = drafts[member.subject] ?? (effective(member) / 100).toFixed(2);
                    const changed = Math.round(Number(value) * 100) !== effective(member);
                    return (
                      <tr key={member.subject}>
                        <td>{member.display_name || member.email || member.subject}</td>
                        <td>{formatMinor(effective(member), currency)}</td>
                        <td>
                          <label className="sr-only" htmlFor={`allocation-${member.subject}`}>
                            Monthly allocation for {member.display_name || member.subject}
                          </label>
                          <input
                            id={`allocation-${member.subject}`}
                            type="number"
                            min="0"
                            step="0.01"
                            value={value}
                            onChange={(event) =>
                              setDrafts((current) => ({
                                ...current,
                                [member.subject]: event.target.value,
                              }))
                            }
                          />
                        </td>
                        <td>
                          <button
                            className="button button--primary"
                            disabled={!changed || busy === member.subject}
                            onClick={() => void save(member)}
                          >
                            Save
                          </button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
            {message && <p role="status">{message}</p>}
          </Panel>
        </>
      ) : (
        <EmptyBlock
          title="No team assigned"
          detail="Ask an administrator to add you to a team."
          Icon={Users}
        />
      )}
    </RoleGuard>
  );
}

function aggregateModels(usageRows: DailyUsage[]): ModelUsage[] {
  return [
    ...usageRows
      .reduce((map, row) => {
        const key = `${row.provider}:${row.model}`;
        const item = map.get(key) ?? {
          provider: row.provider,
          model: row.model,
          spent_minor: 0,
          event_count: 0,
          input_tokens: 0,
          uncached_input_tokens: 0,
          cached_input_tokens: 0,
          cache_write_input_tokens: 0,
          output_tokens: 0,
        };
        item.spent_minor += row.spent_minor;
        item.event_count += row.event_count;
        item.input_tokens += row.input_tokens;
        item.uncached_input_tokens +=
          row.input_tokens - row.cached_input_tokens - row.cache_write_input_tokens;
        item.cached_input_tokens += row.cached_input_tokens;
        item.cache_write_input_tokens += row.cache_write_input_tokens;
        item.output_tokens += row.output_tokens;
        map.set(key, item);
        return map;
      }, new Map<string, ModelUsage>())
      .values(),
  ].sort((a, b) => b.spent_minor - a.spent_minor);
}

export function UsagePage() {
  const user = useSession()!;
  const [range, setRange] = useState<UsagePeriod>(() =>
    usagePeriod(new URLSearchParams(window.location.search).get("days")),
  );
  const [harness, setHarness] = useState("");
  const [provider, setProvider] = useState(
    () => new URLSearchParams(window.location.search).get("provider") ?? "",
  );
  const [selectedModel, setSelectedModel] = useState<{ provider: string; model: string } | null>(
    () => {
      const query = new URLSearchParams(window.location.search);
      const model = query.get("model");
      const selectedProvider = query.get("provider");
      return model && selectedProvider ? { provider: selectedProvider, model } : null;
    },
  );
  const personalUsagePath = useMemo(
    () => withRange(`/api/users/${encodeURIComponent(user.subject)}/usage`, range),
    [user.subject, range],
  );
  const rawUsage = useRemote<DailyUsage[]>(personalUsagePath);
  const budget = useRemote<Budget>("/api/budget");
  const allRows = rawUsage.data ?? [];
  const usageRows = allRows.filter(
    (row) => (!harness || row.harness === harness) && (!provider || row.provider === provider),
  );
  const daily = aggregateDays(usageRows);
  const currency = budget.data?.currency ?? "USD";
  const providers = unique(allRows.map((item) => item.provider));
  const harnesses = unique(allRows.map((row) => row.harness));
  const totals = personalTotals(usageRows);
  const models = aggregateModels(usageRows);
  const harnessTotals = usageRows.reduce(
    (map, row) => map.set(row.harness, (map.get(row.harness) ?? 0) + row.spent_minor),
    new Map<string, number>(),
  );
  const selectedModelRows = selectedModel
    ? usageRows
        .filter(
          (row) => row.provider === selectedModel.provider && row.model === selectedModel.model,
        )
        .sort((a, b) => b.day.localeCompare(a.day) || a.harness.localeCompare(b.harness))
    : [];

  return (
    <>
      <PageHeading
        title="My Usage"
        description="Your request costs, tokens and models for the selected period."
        right={<RangeSelect value={range} onChange={setRange} />}
      />
      <div className="filter-bar">
        <span className="filter-caption">Filter by</span>
        <div className="filter-divider" />
        <label className="filter-select">
          <span className="sr-only">Harness</span>
          <select value={harness} onChange={(event) => setHarness(event.target.value)}>
            <option value="">All harnesses</option>
            {harnesses.map((value) => (
              <option key={value} value={value}>
                {value}
              </option>
            ))}
          </select>
          <ChevronDown size={14} />
        </label>
        <label className="filter-select">
          <span className="sr-only">Provider</span>
          <select value={provider} onChange={(event) => setProvider(event.target.value)}>
            <option value="">All providers</option>
            {providers.map((value) => (
              <option key={value} value={value}>
                {value}
              </option>
            ))}
          </select>
          <ChevronDown size={14} />
        </label>
        {(harness || provider) && (
          <button
            className="text-button"
            onClick={() => {
              setHarness("");
              setProvider("");
            }}
          >
            Clear filters
          </button>
        )}
      </div>
      <div className="metrics-grid usage-metrics">
        <MetricCard
          Icon={Banknote}
          label="Reported request cost"
          value={rawUsage.data ? formatMinor(totals.spent_minor, currency) : "—"}
          detail="For selected period"
          loading={rawUsage.loading}
          error={rawUsage.error}
        />
        <MetricCard
          Icon={Activity}
          label="Requests"
          value={rawUsage.data ? formatCount(totals.event_count) : "—"}
          detail="Completed requests"
          loading={rawUsage.loading}
          error={rawUsage.error}
        />
        <MetricCard
          Icon={Layers3}
          label="Token usage"
          value={rawUsage.data ? formatCount(totals.input_tokens + totals.output_tokens) : "—"}
          detail={`${formatCount(totals.input_tokens)} input · ${formatCount(totals.output_tokens)} output`}
          loading={rawUsage.loading}
          error={rawUsage.error}
        />
        <MetricCard
          Icon={Bot}
          label="Models used"
          value={rawUsage.data ? formatCount(models.length) : "—"}
          detail="Distinct models"
          loading={rawUsage.loading}
          error={rawUsage.error}
        />
      </div>
      <section className="content-grid analytics-grid">
        <Panel className="trend-panel analytics-trend">
          <SectionHeading
            title="Daily reported request cost"
            detail={`Daily spend in ${currency}`}
          />
          {rawUsage.loading ? (
            <LoadingBlock label="Loading usage trend…" />
          ) : rawUsage.error ? (
            <ErrorBlock message={rawUsage.error} onRetry={rawUsage.refresh} />
          ) : daily.length ? (
            <SpendArea data={daily} currency={currency} />
          ) : (
            <EmptyBlock
              title="No usage in this period"
              detail="Try a longer date range or clear the filters."
            />
          )}
        </Panel>
        <Panel className="mix-panel">
          <SectionHeading
            title="Reported request cost by model"
            detail="Share of your personal spend"
          />
          {rawUsage.loading ? (
            <LoadingBlock label="Loading model mix…" />
          ) : rawUsage.error ? (
            <ErrorBlock message={rawUsage.error} onRetry={rawUsage.refresh} />
          ) : models.length ? (
            <ModelMix items={models} currency={currency} />
          ) : (
            <EmptyBlock
              title="No models to show"
              detail="Model mix appears after usage is recorded."
              Icon={Bot}
            />
          )}
        </Panel>
      </section>
      {selectedModel && selectedModelRows.length > 0 && (
        <ModelUsageBreakdown
          model={selectedModel}
          rows={selectedModelRows}
          currency={currency}
          onClose={() => setSelectedModel(null)}
        />
      )}
      <HarnessBreakdown
        items={[...harnessTotals].map(([name, spent_minor]) => ({ harness: name, spent_minor }))}
        currency={currency}
        loading={rawUsage.loading}
        error={rawUsage.error}
      />
      <Panel className="table-panel">
        <SectionHeading
          title="Provider and model details"
          detail="Your personal usage for the selected period"
        />
        {rawUsage.loading ? (
          <LoadingBlock label="Loading model details…" />
        ) : rawUsage.error ? (
          <ErrorBlock message={rawUsage.error} onRetry={rawUsage.refresh} />
        ) : models.length ? (
          <ModelTable
            items={models}
            currency={currency}
            selectedModel={selectedModel}
            onSelect={setSelectedModel}
          />
        ) : (
          <EmptyBlock
            title="No model details yet"
            detail="There are no completed requests in this period."
            Icon={Bot}
          />
        )}
      </Panel>
    </>
  );
}

export function TeamUsagePage() {
  const user = useSession()!;
  const [params, setParams] = useSearchParams();
  const range = usagePeriod(params.get("days"));
  const selected = params.get("category");
  const category = selected === "application" || selected === "agent" ? selected : "human";
  const period = useMemo(() => new URLSearchParams(dateWindow(range)).toString(), [range]);
  const summaryPath = `/api/usage/summary?${period}`;
  const seriesPath = `/api/usage/timeseries?${period}&bucket=day`;
  const summary = useRemote<UsageSummary>(summaryPath);
  const series = useRemote<UsageBucket[]>(seriesPath);
  const currency = summary.data?.currency ?? "USD";
  const harnessTotals = useMemo(() => {
    const totals = new Map<string, number>();
    for (const row of series.data ?? [])
      totals.set(row.harness, (totals.get(row.harness) ?? 0) + row.spent_minor);
    return [...totals].map(([harness, spent_minor]) => ({ harness, spent_minor }));
  }, [series.data]);
  return (
    <RoleGuard allow={["manager", "admin"]}>
      <PageHeading
        title={user.role === "admin" ? "Organization usage" : "Team usage"}
        description={
          user.role === "admin"
            ? "Organization-wide usage across people, bots and applications."
            : "Usage across people, bots and applications in your team."
        }
        right={
          <RangeSelect
            value={range}
            onChange={(days) => setParams({ days: String(days), category })}
          />
        }
      />
      <div className="metrics-grid usage-metrics">
        <MetricCard
          Icon={Banknote}
          label={user.role === "admin" ? "Organization request cost" : "Team request cost"}
          value={summary.data ? formatMinor(summary.data.spent_minor, currency) : "—"}
          detail="Reported for selected period"
          loading={summary.loading}
          error={summary.error}
        />
        <MetricCard
          Icon={Activity}
          label="Requests"
          value={summary.data ? formatCount(summary.data.event_count) : "—"}
          detail="Completed requests"
          loading={summary.loading}
          error={summary.error}
        />
        <MetricCard
          Icon={Layers3}
          label="Tokens"
          value={
            summary.data ? formatCount(summary.data.input_tokens + summary.data.output_tokens) : "—"
          }
          detail="Input and output"
          loading={summary.loading}
          error={summary.error}
        />
        <MetricCard
          Icon={Bot}
          label="Models used"
          value={summary.data ? formatCount(summary.data.model_count) : "—"}
          detail="Distinct models"
          loading={summary.loading}
          error={summary.error}
        />
      </div>
      <TeamUsage
        key={range + category}
        summary={summary.loading || summary.error ? null : summary.data}
        period={period}
        currency={currency}
        category={category}
        onChange={(value) => setParams({ days: String(range), category: value })}
      />
      <HarnessBreakdown
        items={harnessTotals}
        currency={currency}
        loading={series.loading}
        error={series.error}
      />
    </RoleGuard>
  );
}

export function UsageSessionsPage() {
  const [params] = useSearchParams();
  const identityType = params.get("identity_type") ?? "";
  const identity = params.get("identity") ?? "";
  const defaults = useMemo(() => dateWindow(30), []);
  const start = params.get("start") ?? defaults.start;
  const end = params.get("end") ?? defaults.end;
  const period = new URLSearchParams({ start, end });
  const query = new URLSearchParams({ identity_type: identityType, identity });
  const usagePath =
    identityType === "human"
      ? `/api/users/${encodeURIComponent(identity)}/usage?${period}`
      : `/api/workload-identities/usage?${new URLSearchParams({ identity, start, end })}`;
  const usage = useRemote<DailyUsage[]>(usagePath);
  const models = aggregateModels(usage.data ?? []);
  const [selectedModel, setSelectedModel] = useState<{ provider: string; model: string } | null>(
    null,
  );
  const sessions = useRemote<
    {
      session_id: string | null;
      event_count: number;
      spent_minor: number;
      first_seen: string;
      last_seen: string;
      input_tokens: number;
      output_tokens: number;
    }[]
  >(`/api/usage/sessions?${query}&${period}`);
  const budget = useRemote<Budget>("/api/budget");
  const currency = budget.data?.currency ?? "USD";
  return (
    <RoleGuard allow={["member", "manager", "admin"]}>
      <PageHeading
        title="Spend breakdown"
        description={`${identityType === "human" ? "Person" : identityType === "agent" ? "Bot" : "Application"}: ${identity} · ${new Date(start).toLocaleDateString()} – ${new Date(end).toLocaleDateString()}`}
      />
      <div className="metrics-grid usage-metrics">
        <MetricCard
          Icon={Banknote}
          label="Account request cost"
          value={
            usage.data
              ? formatMinor(
                  models.reduce((sum, model) => sum + model.spent_minor, 0),
                  currency,
                )
              : "—"
          }
          detail="Reported for investigation period"
          loading={usage.loading}
          error={usage.error}
        />
        <MetricCard
          Icon={Activity}
          label="Requests"
          value={usage.data ? formatCount(personalTotals(usage.data).event_count) : "—"}
          detail="Completed requests"
          loading={usage.loading}
          error={usage.error}
        />
        <MetricCard
          Icon={Layers3}
          label="Tokens"
          value={
            usage.data
              ? formatCount(
                  personalTotals(usage.data).input_tokens +
                    personalTotals(usage.data).output_tokens,
                )
              : "—"
          }
          detail="Input and output"
          loading={usage.loading}
          error={usage.error}
        />
        <MetricCard
          Icon={Bot}
          label="Models used"
          value={usage.data ? formatCount(models.length) : "—"}
          detail="Distinct models"
          loading={usage.loading}
          error={usage.error}
        />
      </div>
      <section className="content-grid analytics-grid">
        <Panel className="trend-panel analytics-trend">
          <SectionHeading
            title="Daily account spend"
            detail={`Request cost over the investigation period · ${currency}`}
          />
          {usage.loading ? (
            <LoadingBlock label="Loading account trend…" />
          ) : usage.error ? (
            <ErrorBlock message={usage.error} onRetry={usage.refresh} />
          ) : usage.data?.length ? (
            <SpendArea data={aggregateDays(usage.data)} currency={currency} />
          ) : (
            <EmptyBlock title="No account usage" detail="No requests in this period." />
          )}
        </Panel>
        <Panel className="mix-panel">
          <SectionHeading title="Account cost by model" detail="Share of spend in this period" />
          {usage.loading ? (
            <LoadingBlock label="Loading model mix…" />
          ) : usage.error ? (
            <ErrorBlock message={usage.error} onRetry={usage.refresh} />
          ) : models.length ? (
            <ModelMix items={models} currency={currency} />
          ) : (
            <EmptyBlock
              title="No models to show"
              detail="Model mix appears after usage is recorded."
              Icon={Bot}
            />
          )}
        </Panel>
      </section>
      <HarnessBreakdown
        items={[
          ...(usage.data?.reduce(
            (totals, row) =>
              totals.set(row.harness, (totals.get(row.harness) ?? 0) + row.spent_minor),
            new Map<string, number>(),
          ) ?? []),
        ].map(([harness, spent_minor]) => ({ harness, spent_minor }))}
        currency={currency}
        loading={usage.loading}
        error={usage.error}
      />
      <Panel className="table-panel">
        <SectionHeading
          title="Spend by model"
          detail="Select a model to see daily spend and token types."
          action={
            usage.data && (
              <strong>
                {formatMinor(
                  models.reduce((sum, model) => sum + model.spent_minor, 0),
                  currency,
                )}
              </strong>
            )
          }
        />
        {usage.loading ? (
          <LoadingBlock label="Loading model details…" />
        ) : usage.error ? (
          <ErrorBlock message={usage.error} onRetry={usage.refresh} />
        ) : models.length ? (
          <ModelTable
            items={models}
            currency={currency}
            selectedModel={selectedModel}
            onSelect={setSelectedModel}
          />
        ) : (
          <EmptyBlock title="No model usage" detail="No requests in this period." Icon={Bot} />
        )}
      </Panel>
      {selectedModel && (
        <ModelUsageBreakdown
          model={selectedModel}
          rows={(usage.data ?? []).filter(
            (row) => row.provider === selectedModel.provider && row.model === selectedModel.model,
          )}
          currency={currency}
          onClose={() => setSelectedModel(null)}
        />
      )}
      <Panel className="table-panel">
        <SectionHeading
          title="Sessions"
          detail="Spend is summed from attributed request events; requests without an OTel session ID are grouped separately."
        />
        {sessions.loading ? (
          <LoadingBlock label="Loading sessions…" />
        ) : sessions.error ? (
          <ErrorBlock message={sessions.error} onRetry={sessions.refresh} />
        ) : sessions.data?.length ? (
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th>Session</th>
                  <th>First activity</th>
                  <th>Last activity</th>
                  <th>Requests</th>
                  <th>Tokens</th>
                  <th>Spend</th>
                </tr>
              </thead>
              <tbody>
                {sessions.data.map((session) => (
                  <tr key={session.session_id ?? "unattributed"}>
                    <td>
                      <strong>{session.session_id ?? "No session ID"}</strong>
                    </td>
                    <td>{new Date(session.first_seen).toLocaleString()}</td>
                    <td>{new Date(session.last_seen).toLocaleString()}</td>
                    <td>{formatCount(session.event_count)}</td>
                    <td>{formatCount(session.input_tokens + session.output_tokens)}</td>
                    <td className="table-amount">{formatMinor(session.spent_minor, currency)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <EmptyBlock
            title="No sessions found"
            detail="Session spend appears when OTel session attributes are present on usage records."
            Icon={Activity}
          />
        )}
      </Panel>
    </RoleGuard>
  );
}

function TeamUsage({
  summary,
  period,
  category,
  onChange,
  currency,
}: {
  summary: UsageSummary | null;
  period: string;
  category: UserUsage["identity_type"];
  onChange: (category: UserUsage["identity_type"]) => void;
  currency: string;
}) {
  const [offset, setOffset] = useState(0);
  const path = `/api/usage/identities?${period}&limit=100&offset=${offset}&identity_type=${category}`;
  const users = useRemote<{ items: UserUsage[]; limit: number; offset: number; has_more: boolean }>(
    path,
  );
  return (
    <Panel className="table-panel">
      <SectionHeading
        title="Spend by identity"
        detail="Ranked by spend. Select a row for model and session details."
        action={
          users.data &&
          (users.data.has_more || offset > 0) && (
            <span className="table-total">
              Showing {users.data.offset + 1}–{users.data.offset + users.data.items.length}
            </span>
          )
        }
      />
      <div className="identity-tabs" role="tablist" aria-label="Identity category">
        {(
          [
            ["human", "People", summary?.user_count],
            ["agent", "Bots", summary?.agent_count],
            ["application", "Applications", summary?.application_count],
          ] as const
        ).map(([value, label, count]) => (
          <button
            key={value}
            role="tab"
            aria-label={label}
            aria-selected={category === value}
            className={category === value ? "is-active" : ""}
            onClick={() => onChange(value)}
          >
            {label} {count !== undefined && <span>{formatCount(count)}</span>}
          </button>
        ))}
      </div>
      {users.loading ? (
        <LoadingBlock label="Loading identities…" />
      ) : users.error ? (
        <ErrorBlock message={users.error} onRetry={users.refresh} />
      ) : users.data?.items.length ? (
        <div className="table-scroll">
          <table className="identity-table">
            <thead>
              <tr>
                <th>Identity</th>
                <th>Type</th>
                <th>Requests</th>
                <th>Tokens</th>
                <th>Spend</th>
              </tr>
            </thead>
            <tbody>
              {users.data.items.map((item) => (
                <tr className="identity-row" key={`${item.identity_type}:${item.identity}`}>
                  <td>
                    <Link
                      className="person-cell identity-link"
                      aria-label={`View spend breakdown for ${item.name || item.email || item.identity}`}
                      to={`/usage/sessions?${period}&${new URLSearchParams({ identity_type: item.identity_type, identity: item.identity })}`}
                    >
                      <span className="avatar avatar--small">
                        {(item.name || item.email || item.identity).slice(0, 1).toUpperCase() ||
                          "I"}
                      </span>
                      <span>
                        <strong>
                          {item.name || item.email || item.identity} <ArrowUpRight size={13} />
                        </strong>
                        <small>{item.email || item.identity}</small>
                      </span>
                    </Link>
                  </td>
                  <td>{item.identity_type === "human" ? "Person" : item.identity_type}</td>
                  <td data-label="Requests">{formatCount(item.event_count)}</td>
                  <td data-label="Tokens">{formatCount(item.input_tokens + item.output_tokens)}</td>
                  <td data-label="Spend" className="table-amount">
                    {formatMinor(item.spent_minor, currency)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <EmptyBlock
          title="No identity usage yet"
          detail="Spend will appear after a person, agent, or application makes requests."
          Icon={Bot}
        />
      )}
      {users.data && (users.data.has_more || offset > 0) && (
        <div className="admin-page-controls">
          <span>
            Ranked by spend · {users.data.has_more ? "More results available" : "End of results"}
          </span>
          <div>
            <button
              className="button button--secondary button--small"
              disabled={offset === 0 || users.loading}
              onClick={() => setOffset(Math.max(0, offset - users.data!.limit))}
            >
              Previous
            </button>
            <button
              className="button button--secondary button--small"
              disabled={!users.data.has_more || users.loading}
              onClick={() => setOffset(offset + users.data!.limit)}
            >
              Next
            </button>
          </div>
        </div>
      )}
    </Panel>
  );
}

export function RequestsPage() {
  const budget = useRemote<Budget>("/api/budget");
  const requests = useRemote<BudgetRequest[]>("/api/budget-requests");
  const [kind, setKind] = useState<"monthly" | "permanent">("monthly");
  const [amount, setAmount] = useState("");
  const [reason, setReason] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [notice, setNotice] = useState<{ type: "success" | "error"; message: string } | null>(null);
  const currency = budget.data?.currency ?? "USD";

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const amountMinor = Math.round(Number(amount) * 100);
    if (!Number.isFinite(amountMinor) || amountMinor <= 0 || !reason.trim()) {
      setNotice({
        type: "error",
        message: "Enter an amount greater than zero and a reason for your request.",
      });
      return;
    }
    setSubmitting(true);
    setNotice(null);
    try {
      await api("/api/budget-requests", {
        method: "POST",
        body: JSON.stringify({ kind, amount_minor: amountMinor, reason: reason.trim() }),
      });
      setNotice({ type: "success", message: "Your budget request has been submitted." });
      setAmount("");
      setReason("");
      requests.refresh();
    } catch (error) {
      setNotice({
        type: "error",
        message: error instanceof Error ? error.message : "Unable to submit request.",
      });
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <>
      <PageHeading
        title="My requests"
        description="Request a change to your personal budget and track the decision."
      />
      <section className="request-layout">
        <Panel className="request-form-panel">
          <div className="form-intro">
            <span className="form-icon">
              <WalletCards size={19} />
            </span>
            <div>
              <h2>Request a budget change</h2>
              <p>Your manager or budget admin will review it.</p>
            </div>
          </div>
          {budget.data && (
            <div className="form-context">
              <span>Current monthly limit</span>
              <strong>{formatMinor(budget.data.user_limit_minor, currency)}</strong>
            </div>
          )}
          <form className="stacked-form" onSubmit={submit}>
            <label>
              Request type
              <select
                value={kind}
                onChange={(event) => setKind(event.target.value as "monthly" | "permanent")}
              >
                <option value="monthly">Temporary increase · this month</option>
                <option value="permanent">New recurring monthly limit</option>
              </select>
            </label>
            <label>
              Requested amount{" "}
              <div className="amount-input">
                <span>{currency}</span>
                <input
                  required
                  min="0.01"
                  step="0.01"
                  type="number"
                  inputMode="decimal"
                  value={amount}
                  onChange={(event) => setAmount(event.target.value)}
                  placeholder="0.00"
                />
                <small>Enter currency units</small>
              </div>
            </label>
            <label>
              Why do you need this?
              <textarea
                required
                minLength={3}
                value={reason}
                onChange={(event) => setReason(event.target.value)}
                placeholder="Share a little context for the reviewer…"
                rows={4}
              />
            </label>
            {notice && (
              <div className={`form-notice form-notice--${notice.type}`}>
                {notice.type === "success" ? <Check size={16} /> : <X size={16} />}
                {notice.message}
              </div>
            )}
            <button className="button button--primary" type="submit" disabled={submitting}>
              {submitting ? (
                <>
                  <span className="button-spinner" /> Sending…
                </>
              ) : (
                <>
                  <Plus size={16} /> Submit request
                </>
              )}
            </button>
            <small className="form-footnote">
              Amounts are stored in configured currency minor units.
            </small>
          </form>
        </Panel>
        <Panel className="request-history-panel">
          <SectionHeading title="Request history" detail="Your most recent budget changes" />
          {requests.loading ? (
            <LoadingBlock label="Loading requests…" />
          ) : requests.error ? (
            <ErrorBlock message={requests.error} onRetry={requests.refresh} />
          ) : requests.data?.length ? (
            <RequestTable requests={requests.data} currency={currency} />
          ) : (
            <EmptyBlock
              title="Nothing here yet"
              detail="Requests you submit will appear here."
              Icon={ClipboardList}
            />
          )}
        </Panel>
      </section>
    </>
  );
}

export function ApprovalsPage() {
  const user = useSession()!;
  const pending = useRemote<BudgetRequest[]>("/api/budget-requests/pending");
  const all = useRemote<BudgetRequest[]>(user.role === "admin" ? "/api/budget-requests/all" : "");
  const decisions = all.data?.filter((request) => request.status !== "pending");
  const currencyData = useRemote<Budget>("/api/budget");
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const currency = currencyData.data?.currency ?? "USD";

  async function decide(id: string, approve: boolean) {
    setBusy(id);
    setNotice(null);
    try {
      await api(`/api/budget-requests/${encodeURIComponent(id)}/decision`, {
        method: "POST",
        body: JSON.stringify({ approve }),
      });
      setNotice(approve ? "Request approved." : "Request rejected.");
      pending.refresh();
      all.refresh();
    } catch (error) {
      setNotice(error instanceof Error ? error.message : "Unable to record decision.");
    } finally {
      setBusy(null);
    }
  }

  return (
    <RoleGuard allow={["manager", "admin"]}>
      <PageHeading
        title="Approvals"
        description={
          user.role === "admin"
            ? "Review budget requests across the organization."
            : "Review budget requests from people in your team."
        }
      />
      {notice && (
        <div className="notice-banner">
          <Check size={16} />
          {notice}
        </div>
      )}
      <Panel className="table-panel">
        <SectionHeading
          title="Needs your review"
          detail={`${pending.data?.length ?? 0} pending requests`}
        />
        {pending.loading ? (
          <LoadingBlock label="Loading pending requests…" />
        ) : pending.error ? (
          <ErrorBlock message={pending.error} onRetry={pending.refresh} />
        ) : pending.data?.length ? (
          <ApprovalTable
            requests={pending.data.map((request) => ({ ...request, status: "pending" }))}
            currency={currency}
            busy={busy}
            onDecide={decide}
          />
        ) : (
          <EmptyBlock
            title="All caught up"
            detail="There are no pending budget requests in your scope."
            Icon={ShieldCheck}
          />
        )}
      </Panel>
      {user.role === "admin" && (
        <Panel className="table-panel">
          <SectionHeading
            title="Decision history"
            detail="Recent approvals and rejections across the organization"
          />
          {all.loading ? (
            <LoadingBlock label="Loading all requests…" />
          ) : all.error ? (
            <ErrorBlock message={all.error} onRetry={all.refresh} />
          ) : decisions?.length ? (
            <ApprovalTable
              requests={decisions}
              currency={currency}
              busy={busy}
              onDecide={decide}
              allowOverride
            />
          ) : (
            <EmptyBlock
              title="No decisions yet"
              detail="Approved and rejected requests will appear here."
              Icon={ClipboardList}
            />
          )}
        </Panel>
      )}
    </RoleGuard>
  );
}

export function AdminPage() {
  return <AdminSection section="home" />;
}

export function AdminUsersPage() {
  return <AdminSection section="users" />;
}

export function AdminGroupsPage() {
  return <AdminSection section="groups" />;
}

export function AdminWorkloadsPage() {
  return <AdminSection section="workloads" />;
}

export function AdminAttributionPage() {
  const health = useRemote<{
    summary: Record<string, number>;
    unattributed: {
      event_id: string;
      trace_id: string | null;
      session_id: string | null;
      provider: string | null;
      model: string | null;
      status: string;
      detail: string | null;
      received_at: string;
      updated_at: string;
    }[];
  }>("/api/admin/usage-attribution");
  return (
    <RoleGuard allow={["admin"]}>
      <PageHeading
        title="Spend attribution"
        description="Gateway GenAI records received by OTLP that have not been fully attributed to usage."
      />
      <AdminTabs />
      {health.loading ? (
        <LoadingBlock />
      ) : health.error ? (
        <ErrorBlock message={health.error} onRetry={health.refresh} />
      ) : (
        health.data && (
          <>
            <div className="metrics-grid usage-metrics">
              {Object.entries(health.data.summary).map(([status, count]) => (
                <MetricCard
                  key={status}
                  Icon={Activity}
                  label={status.replaceAll("_", " ")}
                  value={formatCount(count)}
                  detail="OTLP receipt records"
                  loading={false}
                  error={null}
                />
              ))}
            </div>
            <Panel className="table-panel">
              <SectionHeading
                title="Unattributed gateway records"
                detail="Latest records without a completed spend attribution; event IDs and trace/session IDs can be used for investigation."
              />
              {health.data.unattributed.length ? (
                <div className="table-scroll">
                  <table>
                    <thead>
                      <tr>
                        <th>Received</th>
                        <th>Reason</th>
                        <th>Provider / model</th>
                        <th>Session</th>
                        <th>Trace</th>
                        <th>Event</th>
                      </tr>
                    </thead>
                    <tbody>
                      {health.data.unattributed.map((item) => (
                        <tr key={item.event_id}>
                          <td>{new Date(item.received_at).toLocaleString()}</td>
                          <td>
                            {item.status}
                            {item.detail ? <small>{item.detail}</small> : null}
                          </td>
                          <td>
                            {item.provider ?? "—"} · {item.model ?? "—"}
                          </td>
                          <td>{item.session_id ?? "—"}</td>
                          <td>{item.trace_id ?? "—"}</td>
                          <td>
                            <code>{item.event_id}</code>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <EmptyBlock
                  title="All received records are attributed"
                  detail="No unmatched receipts are currently recorded."
                  Icon={BadgeCheck}
                />
              )}
            </Panel>
          </>
        )
      )}
    </RoleGuard>
  );
}

export function AuditPage() {
  const [offset, setOffset] = useState(0);
  const audit = useRemote<{
    items: {
      id: number;
      actor_subject: string;
      action: string;
      entity_type: string;
      entity_id: string;
      before_state: unknown;
      after_state: unknown;
      occurred_at: string;
    }[];
    total: number;
    has_more: boolean;
  }>(`/api/audit-events?limit=50&offset=${offset}`);
  return (
    <RoleGuard allow={["admin"]}>
      <PageHeading
        title="Audit history"
        description="Recorded changes to organisation budgets, membership, roles, and identities."
      />
      <AdminTabs />
      {audit.loading ? (
        <LoadingBlock />
      ) : audit.error ? (
        <ErrorBlock message={audit.error} onRetry={audit.refresh} />
      ) : (
        <Panel>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Time</th>
                  <th>Actor</th>
                  <th>Action</th>
                  <th>Entity</th>
                  <th>Before</th>
                  <th>After</th>
                </tr>
              </thead>
              <tbody>
                {(audit.data?.items ?? []).map((item) => (
                  <tr key={item.id}>
                    <td>{shortDate(item.occurred_at)}</td>
                    <td>{item.actor_subject}</td>
                    <td>{item.action}</td>
                    <td>
                      {item.entity_type}: {item.entity_id}
                    </td>
                    <td>
                      <code>{JSON.stringify(item.before_state)}</code>
                    </td>
                    <td>
                      <code>{JSON.stringify(item.after_state)}</code>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <div className="pagination">
            <span>{audit.data?.total ?? 0} recorded changes</span>
            <div>
              <button
                className="button button--quiet"
                disabled={offset === 0}
                onClick={() => setOffset(Math.max(0, offset - 50))}
              >
                Previous
              </button>
              <button
                className="button button--quiet"
                disabled={!audit.data?.has_more}
                onClick={() => setOffset(offset + 50)}
              >
                Next
              </button>
            </div>
          </div>
        </Panel>
      )}
    </RoleGuard>
  );
}

function AdminSection({ section }: { section: "home" | "users" | "groups" | "workloads" }) {
  const groups = useRemote<Group[]>("/api/groups");
  const users = useRemote<ManagedUser[]>("/api/users");
  const budget = useRemote<Budget>("/api/budget");
  const currency = budget.data?.currency ?? "USD";
  const [newName, setNewName] = useState("");
  const [newCap, setNewCap] = useState("");
  const [newWorkloadIdentity, setNewWorkloadIdentity] = useState("");
  const [newWorkloadName, setNewWorkloadName] = useState("");
  const [newWorkloadType, setNewWorkloadType] = useState<"agent" | "application">("agent");
  const [newWorkloadGroup, setNewWorkloadGroup] = useState("");
  const [newWorkloadOwner, setNewWorkloadOwner] = useState("");
  const [newWorkloadBudget, setNewWorkloadBudget] = useState("");
  const [workloadBudgetDrafts, setWorkloadBudgetDrafts] = useState<Record<string, string>>({});
  const [notice, setNotice] = useState<{ type: "success" | "error"; message: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [groupSearch, setGroupSearch] = useState("");
  const [groupPage, setGroupPage] = useState(0);
  const [peopleSearch, setPeopleSearch] = useState("");
  const [workloadSearch, setWorkloadSearch] = useState("");
  const [workloadPage, setWorkloadPage] = useState(0);
  const [roleFilter, setRoleFilter] = useState("all");
  const [peoplePage, setPeoplePage] = useState(0);
  const groupPageSize = 10;
  const peoplePageSize = 25;
  const workloads = useRemote<WorkloadIdentityDirectory>(
    `/api/workload-identities?limit=25&offset=${workloadPage * 25}&search=${encodeURIComponent(workloadSearch)}`,
  );
  const groupsById = useMemo(
    () => new Map((groups.data ?? []).map((group) => [group.id, group])),
    [groups.data],
  );
  const memberCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const person of users.data ?? []) {
      if (person.group_id) counts.set(person.group_id, (counts.get(person.group_id) ?? 0) + 1);
    }
    for (const workload of workloads.data?.group_counts ?? []) {
      counts.set(workload.group_id, (counts.get(workload.group_id) ?? 0) + workload.count);
    }
    return counts;
  }, [users.data, workloads.data]);
  const matchingGroups = useMemo(() => {
    const query = groupSearch.trim().toLocaleLowerCase();
    return (groups.data ?? [])
      .filter((group) => !query || group.name.toLocaleLowerCase().includes(query))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [groups.data, groupSearch]);
  const matchingPeople = useMemo(() => {
    const query = peopleSearch.trim().toLocaleLowerCase();
    return (users.data ?? [])
      .filter((person) => roleFilter === "all" || person.role === roleFilter)
      .filter((person) => {
        if (!query) return true;
        const groupName = groupsById.get(person.group_id ?? "")?.name ?? "";
        return [person.display_name, person.email, person.subject, groupName]
          .filter(Boolean)
          .some((value) => value!.toLocaleLowerCase().includes(query));
      })
      .sort((a, b) =>
        (a.display_name || a.email || a.subject).localeCompare(
          b.display_name || b.email || b.subject,
        ),
      );
  }, [users.data, groupsById, peopleSearch, roleFilter]);
  const visibleGroups = matchingGroups.slice(
    groupPage * groupPageSize,
    (groupPage + 1) * groupPageSize,
  );
  const visiblePeople = matchingPeople.slice(
    peoplePage * peoplePageSize,
    (peoplePage + 1) * peoplePageSize,
  );
  const visibleWorkloads = workloads.data?.items ?? [];
  const managers = (users.data ?? []).filter((person) => person.role === "manager").length;
  const unassigned = (users.data ?? []).filter((person) => !person.group_id).length;

  async function runAction(key: string, message: string, action: () => Promise<unknown>) {
    setBusy(key);
    setNotice(null);
    try {
      await action();
      setNotice({ type: "success", message });
      groups.refresh();
      users.refresh();
      workloads.refresh();
    } catch (error) {
      setNotice({
        type: "error",
        message: error instanceof Error ? error.message : "The change could not be saved.",
      });
    } finally {
      setBusy(null);
    }
  }

  async function createGroup(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const cap = Math.round(Number(newCap) * 100);
    if (!newName.trim() || !Number.isFinite(cap) || cap < 0) return;
    await runAction("new-group", "Group created.", () =>
      api("/api/groups", {
        method: "POST",
        body: JSON.stringify({ name: newName.trim(), monthly_cap_minor: cap }),
      }),
    );
    setNewName("");
    setNewCap("");
  }

  async function updateCap(group: Group, amount: string) {
    const cap = Math.round(Number(amount) * 100);
    if (!Number.isFinite(cap) || cap < 0) return;
    await runAction(`cap-${group.id}`, "Group cap updated.", () =>
      api(`/api/groups/${encodeURIComponent(group.id)}/cap`, {
        method: "PUT",
        body: JSON.stringify({ monthly_cap_minor: cap }),
      }),
    );
  }

  async function assignUser(subject: string, groupId: string) {
    if (!subject || !groupId) return;
    await runAction(`assign-${subject}`, "Group assignment updated.", () =>
      api(`/api/groups/${encodeURIComponent(groupId)}/members/${encodeURIComponent(subject)}`, {
        method: "PUT",
        body: JSON.stringify({}),
      }),
    );
  }

  async function toggleManager(user: ManagedUser) {
    await runAction(`role-${user.subject}`, "User role updated.", () =>
      api(`/api/users/${encodeURIComponent(user.subject)}/manager`, {
        method: "PUT",
        body: JSON.stringify({}),
      }),
    );
  }

  async function createWorkload(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const baseline = Math.round(Number(newWorkloadBudget) * 100);
    if (
      !newWorkloadIdentity.trim() ||
      !newWorkloadName.trim() ||
      !Number.isFinite(baseline) ||
      baseline < 0
    )
      return;
    await runAction(`workload-${newWorkloadIdentity}`, "Workload identity created.", () =>
      api("/api/workload-identities", {
        method: "POST",
        body: JSON.stringify({
          identity: newWorkloadIdentity.trim(),
          identity_type: newWorkloadType,
          name: newWorkloadName.trim(),
          owner_subject: newWorkloadOwner || null,
          group_id: newWorkloadGroup || null,
          baseline_minor: baseline,
        }),
      }),
    );
    setNewWorkloadIdentity("");
    setNewWorkloadName("");
    setNewWorkloadOwner("");
    setNewWorkloadBudget("");
  }

  async function updateWorkload(workload: WorkloadIdentity, update: Partial<WorkloadIdentity>) {
    await runAction(`workload-${workload.identity}`, "Workload identity updated.", () =>
      api(`/api/workload-identities/${encodeURIComponent(workload.identity)}`, {
        method: "PUT",
        body: JSON.stringify({
          name: workload.name,
          owner_subject: workload.owner_subject,
          group_id: workload.group_id,
          baseline_minor: workload.baseline_minor,
          active: workload.active,
          ...update,
        }),
      }),
    );
    setWorkloadBudgetDrafts((drafts) => {
      const next = { ...drafts };
      delete next[workload.identity];
      return next;
    });
  }

  return (
    <RoleGuard allow={["admin"]}>
      <PageHeading
        title={
          section === "home"
            ? "Administration"
            : section === "users"
              ? "People"
              : section === "groups"
                ? "Groups"
                : "Agents and applications"
        }
        description={
          section === "home"
            ? "Manage people, groups, and workload identities."
            : section === "users"
              ? "Review organization membership, roles, and group access."
              : section === "groups"
                ? "Set shared spending limits and assign people to groups."
                : "Manage agent and application identity, ownership, and budgets."
        }
      />
      <AdminTabs />
      {notice && (
        <div className={`notice-banner notice-banner--${notice.type}`}>
          <Check size={16} />
          {notice.message}
        </div>
      )}
      {section === "home" && (
        <section className="admin-overview-grid" aria-label="Organization summary">
          <AdminSummaryCard
            label="People"
            value={users.data?.length ?? null}
            detail="Signed-in identities"
            Icon={Users}
          />
          <AdminSummaryCard
            label="Managers"
            value={users.data ? managers : null}
            detail="Group approvers"
            Icon={ShieldCheck}
          />
          <AdminSummaryCard
            label="Groups"
            value={groups.data?.length ?? null}
            detail="Shared budget scopes"
            Icon={Building2}
          />
          <AdminSummaryCard
            label="Workloads"
            value={workloads.data?.total ?? null}
            detail="Agents and applications"
            Icon={Bot}
          />
          <AdminSummaryCard
            label="Unassigned"
            value={users.data ? unassigned : null}
            detail="People without a group"
            Icon={Activity}
          />
        </section>
      )}
      {section === "groups" && (
        <Panel className="admin-create-panel">
          <SectionHeading
            title="Create a group"
            detail="Set a monthly shared cap for a team or project."
          />
          <form className="inline-form" onSubmit={createGroup}>
            <label>
              Group name
              <input
                value={newName}
                onChange={(event) => setNewName(event.target.value)}
                placeholder="e.g. Research"
                required
              />
            </label>
            <label>
              Monthly shared cap
              <div className="amount-input">
                <span>{currency}</span>
                <input
                  type="number"
                  min="0"
                  step="0.01"
                  value={newCap}
                  onChange={(event) => setNewCap(event.target.value)}
                  placeholder="0.00"
                  required
                />
                <small>currency units</small>
              </div>
            </label>
            <button
              className="button button--primary"
              type="submit"
              disabled={busy === "new-group"}
            >
              {busy === "new-group" ? (
                "Creating…"
              ) : (
                <>
                  <Plus size={16} /> Create group
                </>
              )}
            </button>
          </form>
        </Panel>
      )}

      {section === "workloads" && (
        <Panel className="admin-create-panel">
          <details className="register-workload">
            <summary>
              <h2>Register an agent or application</h2>
            </summary>
            <p>
              Leave the budget blank for no budget. Budget checks will deny requests until you set a
              positive limit.
            </p>
            <form className="inline-form" onSubmit={createWorkload}>
              <label>
                Identity ID
                <input
                  value={newWorkloadIdentity}
                  onChange={(event) => setNewWorkloadIdentity(event.target.value)}
                  placeholder="prod/assistant-agent"
                  required
                />
              </label>
              <label>
                Display name
                <input
                  value={newWorkloadName}
                  onChange={(event) => setNewWorkloadName(event.target.value)}
                  placeholder="Support assistant"
                  required
                />
              </label>
              <label>
                Type
                <select
                  value={newWorkloadType}
                  onChange={(event) =>
                    setNewWorkloadType(event.target.value as "agent" | "application")
                  }
                >
                  <option value="agent">Agent</option>
                  <option value="application">Application</option>
                </select>
              </label>
              <label>
                Group
                <select
                  value={newWorkloadGroup}
                  onChange={(event) => setNewWorkloadGroup(event.target.value)}
                >
                  <option value="">No group</option>
                  {(groups.data ?? []).map((group) => (
                    <option key={group.id} value={group.id}>
                      {group.name}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Owner
                <select
                  value={newWorkloadOwner}
                  onChange={(event) => setNewWorkloadOwner(event.target.value)}
                >
                  <option value="">No owner</option>
                  {(users.data ?? []).map((person) => (
                    <option key={person.subject} value={person.subject}>
                      {person.display_name || person.email || person.subject}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Monthly budget ({currency})
                <input
                  type="number"
                  min="0"
                  step="0.01"
                  placeholder="No budget"
                  value={newWorkloadBudget}
                  onChange={(event) => setNewWorkloadBudget(event.target.value)}
                />
              </label>
              <button
                className="button button--primary"
                type="submit"
                disabled={busy === `workload-${newWorkloadIdentity}`}
              >
                <Plus size={16} /> Register identity
              </button>
            </form>
          </details>
        </Panel>
      )}

      {section === "groups" && (
        <div className="admin-grid">
          <Panel className="table-panel">
            <SectionHeading
              title="Groups"
              detail={
                groups.loading
                  ? "Loading groups…"
                  : `${matchingGroups.length.toLocaleString()} of ${(groups.data?.length ?? 0).toLocaleString()} groups`
              }
            />
            {groups.loading ? (
              <LoadingBlock label="Loading groups…" />
            ) : groups.error ? (
              <ErrorBlock message={groups.error} onRetry={groups.refresh} />
            ) : groups.data?.length ? (
              <>
                <label className="directory-search">
                  <Search size={16} />
                  <span className="sr-only">Search groups</span>
                  <input
                    type="search"
                    placeholder="Search groups"
                    value={groupSearch}
                    onChange={(event) => {
                      setGroupSearch(event.target.value);
                      setGroupPage(0);
                    }}
                  />
                </label>
                {visibleGroups.length ? (
                  <div className="group-list">
                    {visibleGroups.map((group) => (
                      <GroupCard
                        key={group.id}
                        group={group}
                        memberCount={memberCounts.get(group.id) ?? 0}
                        currency={currency}
                        busy={busy === `cap-${group.id}`}
                        onSave={(amount) => updateCap(group, amount)}
                      />
                    ))}
                  </div>
                ) : (
                  <EmptyBlock
                    title="No matching groups"
                    detail="Try a different group name."
                    Icon={Building2}
                  />
                )}
                <DirectoryPager
                  page={groupPage}
                  pageSize={groupPageSize}
                  total={matchingGroups.length}
                  onPage={setGroupPage}
                />
              </>
            ) : (
              <EmptyBlock
                title="No groups created"
                detail="Create a group to set shared limits and assign members."
                Icon={Building2}
              />
            )}
          </Panel>
          <Panel className="table-panel">
            <SectionHeading
              title="Assign a person"
              detail="A person can belong to one group at a time."
            />
            {groups.loading || users.loading ? (
              <LoadingBlock label="Loading groups and people…" />
            ) : groups.error ? (
              <ErrorBlock message={groups.error} onRetry={groups.refresh} />
            ) : users.error ? (
              <ErrorBlock message={users.error} onRetry={users.refresh} />
            ) : groups.data?.length && users.data?.length ? (
              <AssignForm
                users={users.data}
                groups={groups.data}
                busy={Boolean(busy?.startsWith("assign-"))}
                onAssign={assignUser}
              />
            ) : (
              <EmptyBlock
                title="Nothing to assign yet"
                detail="Create a group and sign in at least one person first."
                Icon={Users}
              />
            )}
          </Panel>
        </div>
      )}

      {section === "workloads" && (
        <Panel className="table-panel">
          <SectionHeading
            title="Agents and applications"
            detail={
              workloads.loading
                ? "Loading workload identities…"
                : `${(workloads.data?.total ?? 0).toLocaleString()} ${workloads.data?.total === 1 ? "workload identity" : "workload identities"}`
            }
          />
          {workloads.loading ? (
            <LoadingBlock label="Loading workload identities…" />
          ) : workloads.error ? (
            <ErrorBlock message={workloads.error} onRetry={workloads.refresh} />
          ) : (workloads.data?.total ?? 0) > 0 ? (
            <>
              <label className="directory-search directory-search--wide">
                <Search size={16} />
                <span className="sr-only">Search workload identities by ID, name, or type</span>
                <input
                  type="search"
                  placeholder="Search agents and applications"
                  value={workloadSearch}
                  onChange={(event) => {
                    setWorkloadSearch(event.target.value);
                    setWorkloadPage(0);
                  }}
                />
              </label>
              {visibleWorkloads.length ? (
                <div className="table-scroll">
                  <table className="workload-table">
                    <thead>
                      <tr>
                        <th>Identity</th>
                        <th>Type</th>
                        <th>Monthly budget ({currency})</th>
                        <th>Owner</th>
                        <th>Group</th>
                        <th>Status</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visibleWorkloads.map((workload) => (
                        <tr key={workload.identity}>
                          <td>
                            <strong>{workload.name}</strong>
                            <br />
                            <small>{workload.identity}</small>
                          </td>
                          <td>{workload.identity_type}</td>
                          <td data-label={`Monthly budget (${currency})`}>
                            <label
                              className="workload-budget"
                              htmlFor={`workload-budget-${workload.identity}`}
                            >
                              {workload.baseline_minor === 0 && (
                                <span>
                                  {workload.identity_type === "application"
                                    ? "No budget for this app"
                                    : "No budget for this agent"}
                                </span>
                              )}
                            </label>
                            <input
                              aria-label={`Monthly budget for ${workload.name}`}
                              className="budget-input"
                              placeholder={`Set budget (${currency})`}
                              id={`workload-budget-${workload.identity}`}
                              type="number"
                              min="0"
                              step="0.01"
                              value={
                                workloadBudgetDrafts[workload.identity] ??
                                (workload.baseline_minor
                                  ? (workload.baseline_minor / 100).toFixed(2)
                                  : "")
                              }
                              onChange={(event) =>
                                setWorkloadBudgetDrafts((drafts) => ({
                                  ...drafts,
                                  [workload.identity]: event.target.value,
                                }))
                              }
                              onBlur={() => {
                                const draft = workloadBudgetDrafts[workload.identity];
                                if (draft === undefined) return;
                                const amount = Math.round(Number(draft) * 100);
                                if (
                                  draft.trim() &&
                                  Number.isFinite(amount) &&
                                  amount >= 0 &&
                                  amount !== workload.baseline_minor
                                ) {
                                  void updateWorkload(workload, { baseline_minor: amount });
                                } else {
                                  setWorkloadBudgetDrafts((drafts) => {
                                    const next = { ...drafts };
                                    delete next[workload.identity];
                                    return next;
                                  });
                                }
                              }}
                            />
                          </td>
                          <td data-label="Owner">
                            <select
                              aria-label={`Owner for ${workload.name}`}
                              value={workload.owner_subject ?? ""}
                              onChange={(event) =>
                                void updateWorkload(workload, {
                                  owner_subject: event.target.value || null,
                                })
                              }
                            >
                              <option value="">No owner</option>
                              {(users.data ?? []).map((person) => (
                                <option key={person.subject} value={person.subject}>
                                  {person.display_name || person.email || person.subject}
                                </option>
                              ))}
                            </select>
                          </td>
                          <td data-label="Group">
                            <select
                              aria-label={`Group for ${workload.name}`}
                              value={workload.group_id ?? ""}
                              onChange={(event) =>
                                void updateWorkload(workload, {
                                  group_id: event.target.value || null,
                                })
                              }
                            >
                              <option value="">No group</option>
                              {(groups.data ?? []).map((group) => (
                                <option key={group.id} value={group.id}>
                                  {group.name}
                                </option>
                              ))}
                            </select>
                          </td>
                          <td>
                            <button
                              className="button button--secondary button--small"
                              disabled={busy === `workload-${workload.identity}`}
                              onClick={() =>
                                void updateWorkload(workload, { active: !workload.active })
                              }
                            >
                              {workload.active ? "Deactivate" : "Activate"}
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <EmptyBlock
                  title="No matching workloads"
                  detail="Adjust the search to find a workload identity."
                  Icon={Bot}
                />
              )}
              <DirectoryPager
                page={workloadPage}
                pageSize={25}
                total={workloads.data?.total ?? 0}
                onPage={setWorkloadPage}
              />
            </>
          ) : (
            <EmptyBlock
              title="No workload identities"
              detail="Register an agent or application to assign it a budget and track its usage."
              Icon={Bot}
            />
          )}
        </Panel>
      )}

      {section === "users" && (
        <Panel className="table-panel">
          <SectionHeading
            title="People and access"
            detail={
              users.loading
                ? "Loading people…"
                : `${matchingPeople.length.toLocaleString()} of ${(users.data?.length ?? 0).toLocaleString()} people`
            }
          />
          {users.loading ? (
            <LoadingBlock label="Loading people…" />
          ) : users.error ? (
            <ErrorBlock message={users.error} onRetry={users.refresh} />
          ) : users.data?.length ? (
            <>
              <div className="directory-toolbar">
                <label className="directory-search directory-search--wide">
                  <Search size={16} />
                  <span className="sr-only">Search people by name, email, subject, or group</span>
                  <input
                    type="search"
                    placeholder="Search name, email, subject, or group"
                    value={peopleSearch}
                    onChange={(event) => {
                      setPeopleSearch(event.target.value);
                      setPeoplePage(0);
                    }}
                  />
                </label>
                <label className="directory-filter">
                  <span>Role</span>
                  <select
                    value={roleFilter}
                    onChange={(event) => {
                      setRoleFilter(event.target.value);
                      setPeoplePage(0);
                    }}
                  >
                    <option value="all">All roles</option>
                    <option value="admin">Admins</option>
                    <option value="manager">Managers</option>
                    <option value="member">Members</option>
                  </select>
                </label>
              </div>
              {visiblePeople.length ? (
                <div className="table-scroll">
                  <table>
                    <thead>
                      <tr>
                        <th>Person</th>
                        <th>Role</th>
                        <th>Monthly baseline</th>
                        <th>Group</th>
                        <th>Access</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visiblePeople.map((managed) => {
                        const group = groupsById.get(managed.group_id ?? "");
                        return (
                          <tr key={managed.subject}>
                            <td>
                              <span className="person-cell">
                                <span className="avatar avatar--small">
                                  {(managed.display_name || managed.email || managed.subject)
                                    .slice(0, 1)
                                    .toUpperCase()}
                                </span>
                                <span>
                                  <strong>
                                    {managed.display_name || managed.email || managed.subject}
                                  </strong>
                                  <small>{managed.email || managed.subject}</small>
                                </span>
                              </span>
                            </td>
                            <td>
                              <RoleBadge role={managed.role} />
                            </td>
                            <td className="table-amount">
                              {formatMinor(managed.baseline_minor, currency)}
                            </td>
                            <td>{group?.name ?? <span className="muted">No group</span>}</td>
                            <td>
                              {managed.role === "admin" ? (
                                <span className="muted">Protected</span>
                              ) : (
                                <button
                                  className="button button--secondary button--small"
                                  disabled={busy === `role-${managed.subject}`}
                                  onClick={() => toggleManager(managed)}
                                >
                                  {managed.role === "manager" ? "Remove manager" : "Make manager"}
                                </button>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              ) : (
                <EmptyBlock
                  title="No matching people"
                  detail="Adjust your search or role filter."
                  Icon={Users}
                />
              )}
              <DirectoryPager
                page={peoplePage}
                pageSize={peoplePageSize}
                total={matchingPeople.length}
                onPage={setPeoplePage}
              />
            </>
          ) : (
            <EmptyBlock
              title="No people yet"
              detail="People appear after they sign in through OIDC."
              Icon={Users}
            />
          )}
        </Panel>
      )}
    </RoleGuard>
  );
}

function AdminTabs() {
  return (
    <nav className="admin-tabs" aria-label="Administration navigation">
      <NavLink end to="/admin" className={({ isActive }) => (isActive ? "is-active" : "")}>
        Summary
      </NavLink>
      <NavLink to="/admin/users" className={({ isActive }) => (isActive ? "is-active" : "")}>
        People
      </NavLink>
      <NavLink to="/admin/groups" className={({ isActive }) => (isActive ? "is-active" : "")}>
        Groups
      </NavLink>
      <NavLink to="/admin/workloads" className={({ isActive }) => (isActive ? "is-active" : "")}>
        Agents and apps
      </NavLink>
      <NavLink to="/admin/audit" className={({ isActive }) => (isActive ? "is-active" : "")}>
        Audit history
      </NavLink>
      <NavLink to="/admin/attribution" className={({ isActive }) => (isActive ? "is-active" : "")}>
        Spend attribution
      </NavLink>
    </nav>
  );
}

function BudgetCard({
  budget,
  loading,
  error,
  currency,
}: {
  budget: Budget | null;
  loading: boolean;
  error: string | null;
  currency: string;
}) {
  const used = budget?.user_limit_minor
    ? Math.min(100, (budget.user_spent_minor / budget.user_limit_minor) * 100)
    : 0;
  const daysInMonth = budget?.month
    ? new Date(Number(budget.month.slice(0, 4)), Number(budget.month.slice(5, 7)), 0).getDate()
    : new Date(new Date().getFullYear(), new Date().getMonth() + 1, 0).getDate();
  const dayOfMonth = Math.min(new Date().getDate(), daysInMonth);
  const projected =
    budget && dayOfMonth > 0 ? (budget.user_spent_minor / dayOfMonth) * daysInMonth : 0;
  const projectedPercent = budget?.user_limit_minor
    ? Math.round((projected / budget.user_limit_minor) * 100)
    : 0;
  return (
    <Panel className="budget-card">
      <div className="budget-card-top">
        <span className="budget-icon">
          <WalletCards size={19} />
        </span>
        <span className="budget-period">
          <CalendarDays size={14} /> Monthly budget
        </span>
      </div>
      <div className="budget-label">Personal spend</div>
      {loading ? (
        <div className="budget-loading">
          <span className="spinner" />
        </div>
      ) : error ? (
        <ErrorBlock message={error} />
      ) : (
        <>
          <div className="budget-amount">
            {formatMinor(budget?.user_spent_minor ?? 0, currency)}
            <span> / {formatMinor(budget?.user_limit_minor ?? 0, currency)}</span>
          </div>
          <div className="progress-track">
            <span style={{ width: `${used}%` }} />
          </div>
          <div className="progress-caption">
            <span>{used.toFixed(0)}% used</span>
            <strong>
              {formatMinor(
                Math.max(0, (budget?.user_limit_minor ?? 0) - (budget?.user_spent_minor ?? 0)),
                currency,
              )}{" "}
              remaining
            </strong>
          </div>
          <div className="budget-projection">
            <span>Month-end estimate</span>
            <strong>{formatMinor(projected, currency)}</strong>
            <small>{projectedPercent}% of budget at current pace</small>
          </div>
        </>
      )}
    </Panel>
  );
}

function StatCard({
  Icon,
  label,
  value,
  detail,
  tone,
  loading,
  error,
}: {
  Icon: LucideIcon;
  label: string;
  value: string;
  detail: string;
  tone: string;
  loading: boolean;
  error: string | null;
}) {
  return (
    <Panel className="stat-card">
      <span className={`stat-icon stat-icon--${tone}`}>
        <Icon size={17} />
      </span>
      <div className="stat-text">
        <span>{label}</span>
        <strong>{loading ? "—" : error ? "Unavailable" : value}</strong>
        <small>{error ?? detail}</small>
      </div>
    </Panel>
  );
}

function MetricCard({
  Icon,
  label,
  value,
  detail,
  loading,
  error,
}: {
  Icon: LucideIcon;
  label: string;
  value: string;
  detail: string;
  loading: boolean;
  error: string | null;
}) {
  return (
    <Panel className="metric-card">
      <span className="metric-icon">
        <Icon size={18} />
      </span>
      <span className="metric-label">{label}</span>
      <strong>{loading ? "—" : error ? "—" : value}</strong>
      <small className={error ? "metric-error" : ""}>{error ?? detail}</small>
    </Panel>
  );
}

function Panel({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <section className={`panel ${className}`}>{children}</section>;
}

function RangeSelect({
  value,
  onChange,
}: {
  value: UsagePeriod;
  onChange: (value: UsagePeriod) => void;
}) {
  return (
    <label className="range-select">
      <CalendarDays size={15} />
      <span className="sr-only">Date range</span>
      <select value={value} onChange={(event) => onChange(usagePeriod(event.target.value))}>
        {rangeOptions.map((option) => (
          <option key={option} value={option}>
            {option === "month" ? "Month to date" : `${option} days`}
          </option>
        ))}
      </select>
      <ChevronDown size={14} />
    </label>
  );
}

function SpendArea({
  data,
  currency,
}: {
  data: { date: string; spent_minor: number }[];
  currency: string;
}) {
  return (
    <div className="chart-wrap">
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={data} margin={{ top: 10, right: 14, left: -13, bottom: 0 }}>
          <defs>
            <linearGradient id="spend-fill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#5267e8" stopOpacity={0.19} />
              <stop offset="90%" stopColor="#5267e8" stopOpacity={0.01} />
            </linearGradient>
          </defs>
          <CartesianGrid vertical={false} stroke="#e9edf4" strokeDasharray="3 5" />
          <XAxis
            dataKey="date"
            tickFormatter={axisDate}
            tickLine={false}
            axisLine={false}
            tick={{ fill: "#8791a6", fontSize: 11 }}
            minTickGap={35}
          />
          <YAxis
            tickFormatter={(value: number) => formatMinor(value, currency)}
            tickLine={false}
            axisLine={false}
            tick={{ fill: "#8791a6", fontSize: 11 }}
            width={82}
          />
          <Tooltip
            labelFormatter={(label) => fullDate(String(label))}
            formatter={(value) => [formatMinor(Number(value), currency), "Spend"]}
            contentStyle={{
              border: "1px solid #e3e8f1",
              borderRadius: 12,
              boxShadow: "0 10px 28px #16203a14",
              fontSize: 12,
            }}
          />
          <Area
            type="monotone"
            dataKey="spent_minor"
            stroke="#5267e8"
            strokeWidth={2.5}
            fill="url(#spend-fill)"
            activeDot={{ r: 5, fill: "#5267e8", stroke: "white", strokeWidth: 2 }}
          />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}

function BudgetTrajectory({
  data,
  limit,
  currency,
  month,
}: {
  data: { date: string; spent_minor: number }[];
  limit: number;
  currency: string;
  month?: string;
}) {
  const points = useMemo(() => {
    const now = new Date();
    const year = month ? Number(month.slice(0, 4)) : now.getFullYear();
    const monthNumber = month ? Number(month.slice(5, 7)) : now.getMonth() + 1;
    const days = new Date(year, monthNumber, 0).getDate();
    const today = Math.min(now.getDate(), days);
    const daily = new Map(data.map((item) => [item.date, item.spent_minor]));
    let running = 0;
    const monthDays = Array.from({ length: days }, (_, index) => {
      const date = `${year}-${String(monthNumber).padStart(2, "0")}-${String(index + 1).padStart(2, "0")}`;
      running += daily.get(date) ?? 0;
      return { date, actual: index + 1 <= today ? running : null, total: running };
    });
    const currentSpend = monthDays[today - 1]?.total ?? 0;
    return monthDays.map((item, index) => ({
      ...item,
      projection: index + 1 >= today ? (currentSpend / today) * (index + 1) : null,
      budget: limit,
    }));
  }, [data, limit, month]);
  return (
    <div className="chart-wrap">
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={points} margin={{ top: 10, right: 14, left: -13, bottom: 0 }}>
          <CartesianGrid vertical={false} stroke="#e9edf4" strokeDasharray="3 5" />
          <XAxis
            dataKey="date"
            tickFormatter={axisDate}
            tickLine={false}
            axisLine={false}
            tick={{ fill: "#8791a6", fontSize: 11 }}
            minTickGap={35}
          />
          <YAxis
            tickFormatter={(value: number) => formatMinor(value, currency)}
            tickLine={false}
            axisLine={false}
            tick={{ fill: "#8791a6", fontSize: 11 }}
            width={82}
          />
          <Tooltip
            labelFormatter={(label) => fullDate(String(label))}
            formatter={(value, name) => {
              const label = String(name);
              return [
                formatMinor(Number(value), currency),
                label === "Actual spend"
                  ? "Actual spend"
                  : label === "Projected spend"
                    ? "Estimated spend"
                    : "Monthly budget",
              ];
            }}
          />
          <Area
            type="monotone"
            dataKey="actual"
            name="Actual spend"
            stroke="#5267e8"
            strokeWidth={2.5}
            fill="#5267e82b"
            connectNulls={false}
          />
          <Line
            type="monotone"
            dataKey="projection"
            name="Projected spend"
            stroke="#18a889"
            strokeWidth={2}
            strokeDasharray="6 5"
            dot={false}
            connectNulls
          />
          <Line
            type="linear"
            dataKey="budget"
            name="Monthly budget"
            stroke="#e39c35"
            strokeWidth={2}
            strokeDasharray="4 4"
            dot={false}
          />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}

function HarnessBreakdown({
  items,
  currency,
  loading,
  error,
}: {
  items: { harness: string; spent_minor: number }[];
  currency: string;
  loading: boolean;
  error: string | null;
}) {
  const max = Math.max(0, ...items.map((item) => item.spent_minor)) || 1;
  return (
    <Panel className="harness-panel">
      <SectionHeading
        title="Spend by harness"
        detail="Compare spend across the tools making requests"
      />
      {loading ? (
        <LoadingBlock label="Loading harness usage…" />
      ) : error ? (
        <ErrorBlock message={error} />
      ) : items.length ? (
        <div className="harness-list">
          {items
            .sort((a, b) => b.spent_minor - a.spent_minor)
            .map((item) => (
              <div className="harness-row" key={item.harness}>
                <strong>{item.harness}</strong>
                <span className="harness-track">
                  <i style={{ width: `${(item.spent_minor / max) * 100}%` }} />
                </span>
                <span>{formatMinor(item.spent_minor, currency)}</span>
              </div>
            ))}
        </div>
      ) : (
        <EmptyBlock
          title="No harness usage yet"
          detail="Harness spend will appear after completed requests."
        />
      )}
    </Panel>
  );
}

function ModelMix({ items, currency }: { items: ModelUsage[]; currency: string }) {
  const palette = ["#5569e8", "#24a982", "#e5a63c", "#9467d9", "#f27e71", "#96a1b5"];
  const total = items.reduce((sum, item) => sum + item.spent_minor, 0);
  const first = items
    .slice(0, 5)
    .map((item, index) => ({ name: item.model, value: item.spent_minor, color: palette[index] }));
  const other = items.slice(5).reduce((sum, item) => sum + item.spent_minor, 0);
  const data =
    other > 0 ? [...first, { name: "Other models", value: other, color: palette[5] }] : first;
  return (
    <>
      <div className="mix-chart">
        <ResponsiveContainer width="100%" height="100%">
          <PieChart>
            <Pie
              data={data}
              dataKey="value"
              nameKey="name"
              innerRadius="66%"
              outerRadius="88%"
              paddingAngle={3}
              stroke="none"
            >
              {data.map((item) => (
                <Cell key={item.name} fill={item.color} />
              ))}
            </Pie>
            <Tooltip
              formatter={(value) => [formatMinor(Number(value), currency), "Spend"]}
              contentStyle={{ border: "1px solid #e3e8f1", borderRadius: 12, fontSize: 12 }}
            />
          </PieChart>
        </ResponsiveContainer>
        <div className="mix-total">
          <strong>{formatMinor(total, currency)}</strong>
          <span>Total spend</span>
        </div>
      </div>
      <div className="mix-legend">
        {data.map((item) => (
          <div className="mix-legend-row" key={item.name}>
            <span>
              <i style={{ background: item.color }} />
              {item.name}
            </span>
            <strong>{total ? `${Math.round((item.value / total) * 100)}%` : "0%"}</strong>
          </div>
        ))}
      </div>
    </>
  );
}

function ModelTable({
  items,
  currency,
  selectedModel,
  onSelect,
}: {
  items: ModelUsage[];
  currency: string;
  selectedModel: { provider: string; model: string } | null;
  onSelect: (model: { provider: string; model: string }) => void;
}) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th>Provider / model</th>
            <th>Requests</th>
            <th>Input tokens</th>
            <th>Output tokens</th>
            <th>Spend</th>
          </tr>
        </thead>
        <tbody>
          {items.map((item) => (
            <tr key={`${item.provider}-${item.model}`}>
              <td>
                <span className="model-cell">
                  <span className="provider-mark">
                    <Bot size={15} />
                  </span>
                  <span>
                    <button
                      className="model-select"
                      aria-pressed={
                        selectedModel?.provider === item.provider &&
                        selectedModel.model === item.model
                      }
                      onClick={() => onSelect({ provider: item.provider, model: item.model })}
                    >
                      {item.model}
                    </button>
                    <small>{item.provider}</small>
                  </span>
                </span>
              </td>
              <td>{formatCount(item.event_count)}</td>
              <td>{formatCount(item.input_tokens)}</td>
              <td>{formatCount(item.output_tokens)}</td>
              <td className="table-amount">{formatMinor(item.spent_minor, currency)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function ModelUsageBreakdown({
  model,
  rows,
  currency,
  onClose,
}: {
  model: { provider: string; model: string };
  rows: DailyUsage[];
  currency: string;
  onClose: () => void;
}) {
  const totals = rows.reduce(
    (sum, row) => ({
      spent_minor: sum.spent_minor + row.spent_minor,
      uncached_input:
        sum.uncached_input +
        row.input_tokens -
        row.cached_input_tokens -
        row.cache_write_input_tokens,
      cached_input: sum.cached_input + row.cached_input_tokens,
      cache_write: sum.cache_write + row.cache_write_input_tokens,
      output: sum.output + row.output_tokens,
    }),
    { spent_minor: 0, uncached_input: 0, cached_input: 0, cache_write: 0, output: 0 },
  );
  return (
    <Panel className="table-panel model-breakdown">
      <SectionHeading
        title={`${model.model} breakdown`}
        detail={`${model.provider} · daily spend and token types`}
        action={
          <button className="text-button" onClick={onClose}>
            Close details
          </button>
        }
      />
      <div className="model-breakdown-metrics">
        <div>
          <span>Spend</span>
          <strong>{formatMinor(totals.spent_minor, currency)}</strong>
        </div>
        <div>
          <span>Uncached input</span>
          <strong>{formatCount(totals.uncached_input)}</strong>
        </div>
        <div>
          <span>Cached input</span>
          <strong>{formatCount(totals.cached_input)}</strong>
        </div>
        <div>
          <span>Cache write</span>
          <strong>{formatCount(totals.cache_write)}</strong>
        </div>
        <div>
          <span>Output</span>
          <strong>{formatCount(totals.output)}</strong>
        </div>
      </div>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th>Date</th>
              <th>Harness</th>
              <th>Spend</th>
              <th>Uncached input</th>
              <th>Cached input</th>
              <th>Cache write</th>
              <th>Output</th>
              <th>Requests</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={`${row.day}-${row.harness}-${row.provider}-${row.model}`}>
                <td>{fullDate(row.day)}</td>
                <td>{row.harness}</td>
                <td className="table-amount">{formatMinor(row.spent_minor, currency)}</td>
                <td>
                  {formatCount(
                    row.input_tokens - row.cached_input_tokens - row.cache_write_input_tokens,
                  )}
                </td>
                <td>{formatCount(row.cached_input_tokens)}</td>
                <td>{formatCount(row.cache_write_input_tokens)}</td>
                <td>{formatCount(row.output_tokens)}</td>
                <td>{formatCount(row.event_count)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Panel>
  );
}

function RequestTable({ requests, currency }: { requests: BudgetRequest[]; currency: string }) {
  return (
    <div className="table-scroll">
      <table className="request-table">
        <thead>
          <tr>
            <th>Request</th>
            <th>Submitted</th>
            <th>Amount</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {requests.map((request) => (
            <tr key={request.id}>
              <td>
                <span className="request-kind">
                  {request.kind === "monthly" ? "Temporary increase" : "Recurring limit"}
                </span>
                <small className="request-reason">{request.reason}</small>
              </td>
              <td>{shortDate(request.requested_at)}</td>
              <td className="table-amount">{formatMinor(request.amount_minor, currency)}</td>
              <td>
                <StatusBadge status={request.status} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function ApprovalTable({
  requests,
  currency,
  busy,
  onDecide,
  allowOverride = false,
}: {
  requests: BudgetRequest[];
  currency: string;
  busy: string | null;
  onDecide: (id: string, approve: boolean) => void;
  allowOverride?: boolean;
}) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th>Person</th>
            <th>Request</th>
            <th>Amount</th>
            <th>Reason</th>
            <th>Status</th>
            <th>Decision</th>
          </tr>
        </thead>
        <tbody>
          {requests.map((request) => (
            <tr key={request.id}>
              <td>
                <span className="person-cell">
                  <span className="avatar avatar--small">
                    {(request.subject ?? "U").slice(0, 1).toUpperCase()}
                  </span>
                  <span>
                    <strong>{request.subject}</strong>
                    <small>{shortDate(request.requested_at)}</small>
                  </span>
                </span>
              </td>
              <td>{request.kind === "monthly" ? "Temporary" : "Recurring"}</td>
              <td className="table-amount">{formatMinor(request.amount_minor, currency)}</td>
              <td className="reason-cell">{request.reason}</td>
              <td>
                <StatusBadge status={request.status} />
              </td>
              <td>
                {request.status === "pending" || allowOverride ? (
                  <span className="decision-actions">
                    <button
                      title="Approve request"
                      className="decision-button decision-button--approve"
                      disabled={busy === request.id}
                      onClick={() => onDecide(request.id, true)}
                    >
                      <Check size={15} />
                    </button>
                    <button
                      title="Reject request"
                      className="decision-button decision-button--reject"
                      disabled={busy === request.id}
                      onClick={() => onDecide(request.id, false)}
                    >
                      <X size={15} />
                    </button>
                  </span>
                ) : (
                  <span className="muted">Recorded</span>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function GroupCard({
  group,
  memberCount,
  currency,
  busy,
  onSave,
}: {
  group: Group;
  memberCount: number;
  currency: string;
  busy: boolean;
  onSave: (amount: string) => void;
}) {
  const [cap, setCap] = useState((group.monthly_cap_minor / 100).toFixed(2));
  const unchanged = Math.round(Number(cap) * 100) === group.monthly_cap_minor;
  return (
    <form
      className="group-card"
      onSubmit={(event) => {
        event.preventDefault();
        onSave(cap);
      }}
    >
      <div className="group-card-title">
        <span className="group-avatar">
          <Building2 size={17} />
        </span>
        <div>
          <strong>{group.name}</strong>
          <small>{memberCount.toLocaleString()} identities · Shared monthly cap</small>
        </div>
      </div>
      <label className="cap-input">
        <span className="sr-only">Cap for {group.name}</span>
        <input
          type="number"
          min="0"
          step="0.01"
          value={cap}
          onChange={(event) => setCap(event.target.value)}
        />
        <span>{currency}</span>
      </label>
      <button className="button button--secondary button--small" disabled={busy || unchanged}>
        {busy ? "Saving…" : unchanged ? "Saved" : "Save cap"}
      </button>
    </form>
  );
}

function AssignForm({
  users,
  groups,
  busy,
  onAssign,
}: {
  users: ManagedUser[];
  groups: Group[];
  busy: boolean;
  onAssign: (subject: string, group: string) => void;
}) {
  const [personChoice, setPersonChoice] = useState("");
  const [groupChoice, setGroupChoice] = useState("");
  const personOptions = personChoice.trim()
    ? users
        .filter((user) => {
          const value = `${user.display_name || user.email || user.subject} · ${user.email || user.subject}`;
          return value.toLocaleLowerCase().includes(personChoice.toLocaleLowerCase());
        })
        .slice(0, 15)
    : [];
  const groupOptions = groupChoice.trim()
    ? groups
        .filter((group) =>
          `${group.name} · ${group.id.slice(0, 8)}`
            .toLocaleLowerCase()
            .includes(groupChoice.toLocaleLowerCase()),
        )
        .slice(0, 15)
    : [];
  const selectedPerson = users.find(
    (user) =>
      `${user.display_name || user.email || user.subject} · ${user.email || user.subject}` ===
      personChoice,
  );
  const selectedGroup = groups.find(
    (group) => `${group.name} · ${group.id.slice(0, 8)}` === groupChoice,
  );
  const alreadyAssigned = selectedPerson?.group_id === selectedGroup?.id;
  return (
    <form
      className="stacked-form assign-form"
      onSubmit={(event) => {
        event.preventDefault();
        if (selectedPerson && selectedGroup) onAssign(selectedPerson.subject, selectedGroup.id);
      }}
    >
      <label>
        Person
        <input
          type="search"
          list="admin-person-options"
          placeholder="Type a name, email, or subject"
          value={personChoice}
          onChange={(event) => setPersonChoice(event.target.value)}
          required
        />
        <datalist id="admin-person-options">
          {personOptions.map((user) => (
            <option
              key={user.subject}
              value={`${user.display_name || user.email || user.subject} · ${user.email || user.subject}`}
            />
          ))}
        </datalist>
      </label>
      <label>
        Group
        <input
          type="search"
          list="admin-group-options"
          placeholder="Type a group name"
          value={groupChoice}
          onChange={(event) => setGroupChoice(event.target.value)}
          required
        />
        <datalist id="admin-group-options">
          {groupOptions.map((group) => (
            <option key={group.id} value={`${group.name} · ${group.id.slice(0, 8)}`} />
          ))}
        </datalist>
      </label>
      <button
        className="button button--primary"
        disabled={busy || !selectedPerson || !selectedGroup || alreadyAssigned}
      >
        <Users size={16} /> {alreadyAssigned ? "Already in this group" : "Assign to group"}
      </button>
      <p className="form-footnote">This replaces the person’s current group assignment.</p>
    </form>
  );
}

function AdminSummaryCard({
  label,
  value,
  detail,
  Icon,
}: {
  label: string;
  value: number | null;
  detail: string;
  Icon: LucideIcon;
}) {
  return (
    <div className="admin-summary-card">
      <span className="admin-summary-icon">
        <Icon size={17} />
      </span>
      <div>
        <span>{label}</span>
        <strong>{value === null ? "—" : value.toLocaleString()}</strong>
        <small>{detail}</small>
      </div>
    </div>
  );
}

function DirectoryPager({
  page,
  pageSize,
  total,
  onPage,
}: {
  page: number;
  pageSize: number;
  total: number;
  onPage: (page: number) => void;
}) {
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const first = total === 0 ? 0 : page * pageSize + 1;
  const last = Math.min(total, (page + 1) * pageSize);
  return (
    <div className="admin-page-controls">
      <span>
        Showing {first.toLocaleString()}–{last.toLocaleString()} of {total.toLocaleString()}
      </span>
      <div>
        <button
          className="button button--secondary button--small"
          disabled={page === 0}
          onClick={() => onPage(Math.max(0, page - 1))}
        >
          Previous
        </button>
        <span className="page-count">
          Page {Math.min(page + 1, pageCount)} of {pageCount}
        </span>
        <button
          className="button button--secondary button--small"
          disabled={page + 1 >= pageCount}
          onClick={() => onPage(Math.min(pageCount - 1, page + 1))}
        >
          Next
        </button>
      </div>
    </div>
  );
}

function StatusBadge({ status }: { status: BudgetRequest["status"] }) {
  return (
    <span className={`status-badge status-badge--${status}`}>
      <i />
      {status}
    </span>
  );
}

function RoleBadge({ role }: { role: string }) {
  return <span className={`role-badge role-badge--${role}`}>{role}</span>;
}

function aggregateDays(
  rows: DailyUsage[],
): { date: string; spent_minor: number; input_tokens: number; output_tokens: number }[] {
  const totals = new Map<
    string,
    { date: string; spent_minor: number; input_tokens: number; output_tokens: number }
  >();
  for (const row of rows) {
    const date = row.day;
    const current = totals.get(date) ?? { date, spent_minor: 0, input_tokens: 0, output_tokens: 0 };
    current.spent_minor += row.spent_minor;
    current.input_tokens += row.input_tokens;
    current.output_tokens += row.output_tokens;
    totals.set(date, current);
  }
  return [...totals.values()].sort((a, b) => a.date.localeCompare(b.date));
}

function axisDate(value: string) {
  return new Date(value).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    timeZone: getDisplayTimezone() ?? "UTC",
  });
}

function fullDate(value: string) {
  return new Date(value).toLocaleDateString(undefined, {
    month: "long",
    day: "numeric",
    year: "numeric",
    timeZone: getDisplayTimezone() ?? "UTC",
  });
}

function shortDate(value: string) {
  return new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
    timeZone: getDisplayTimezone(),
  }).format(new Date(value));
}

function unique(values: string[]) {
  return [...new Set(values.filter(Boolean))].sort((a, b) => a.localeCompare(b));
}
