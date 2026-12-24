export type Role = "member" | "manager" | "admin";

export interface User {
  timezone?: string;
  identity_type: "human";
  subject: string;
  email: string | null;
  display_name: string | null;
  role: Role;
  group_id: string | null;
  baseline_minor: number;
}

export interface Budget {
  currency: string;
  month: string;
  user_limit_minor: number;
  user_spent_minor: number;
  group_limit_minor: number | null;
  group_spent_minor: number | null;
}

export interface BudgetRequest {
  id: string;
  subject?: string;
  kind: "permanent" | "monthly";
  amount_minor: number;
  reason: string;
  status: "pending" | "approved" | "rejected";
  requested_at: string;
  decided_at?: string | null;
}

export interface UsageSummary {
  start: string;
  end: string;
  currency: string;
  spent_minor: number;
  event_count: number;
  user_count: number;
  workload_identity_count: number;
  agent_count: number;
  application_count: number;
  harness_count: number;
  model_count: number;
  input_tokens: number;
  output_tokens: number;
  cached_input_tokens: number;
  cache_write_input_tokens: number;
}

export interface UsageBucket {
  bucket: string;
  harness: string;
  provider: string;
  model: string;
  spent_minor: number;
  event_count: number;
  input_tokens: number;
  output_tokens: number;
  cached_input_tokens: number;
  cache_write_input_tokens: number;
}

export interface ModelUsage {
  provider: string;
  model: string;
  spent_minor: number;
  event_count: number;
  input_tokens: number;
  uncached_input_tokens: number;
  cached_input_tokens: number;
  cache_write_input_tokens: number;
  output_tokens: number;
}

export interface UserUsage {
  identity_type: "human" | "agent" | "application";
  identity: string;
  subject: string | null;
  name: string;
  email: string;
  spent_minor: number;
  event_count: number;
  harness_count: number;
  input_tokens: number;
  output_tokens: number;
  cached_input_tokens: number;
}

export interface Group {
  id: string;
  name: string;
  monthly_cap_minor: number;
}

export interface ManagedUser extends User {}

export interface WorkloadIdentity {
  identity: string;
  identity_type: "agent" | "application";
  name: string;
  owner_subject: string | null;
  group_id: string | null;
  baseline_minor: number;
  active: boolean;
  created_at: string;
  updated_at: string;
}

export interface WorkloadIdentityDirectory {
  items: WorkloadIdentity[];
  limit: number;
  offset: number;
  total: number;
  has_more: boolean;
  group_counts: { group_id: string; count: number }[];
}

export interface DailyUsage {
  day: string;
  harness: string;
  provider: string;
  model: string;
  spent_minor: number;
  event_count: number;
  input_tokens: number;
  output_tokens: number;
  cached_input_tokens: number;
  cache_write_input_tokens: number;
}
