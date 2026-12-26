// Shapes from docs/contract.md and src/engine.rs.

export type Decision = 'LEND' | 'CHECK' | 'DECLINE' | 'PENDING';

export interface Evidence {
  doc_id: string;
  fact_id: string;
  quote: string;
  speaker: string;
  supports: boolean;
  weight: 'office' | 'witness' | 'gains' | 'hearsay';
}

export interface Claim {
  key: string;
  status: 'true' | 'false' | 'open';
  text: string;
  reason: string;
  evidence: Evidence[];
  moves: boolean;
}

export interface Step {
  text: string;
  docs: string[];
  owners: Record<string, string>;
}

export interface FileResult {
  low_decimals: number;
  high_decimals: number;
  low_limit: number;
  high_limit: number;
  safe_amount: number;
  claims: Claim[];
  low_path: Step[];
  high_path: Step[];
  doubt: string | null;
}

export interface DeskFile {
  file_id: string;
  borrower: string;
  plot: string;
  requested: number;
  decision: Decision;
  result: FileResult | null;
  problem: string | null;
  next_check: string | null;
  checks: { check_id: string; what: string; days: number; fee: number }[];
}

export type Fact = Record<string, unknown> & { id: string; doc_id: string; file_id: string; quote: string };

export interface Paper {
  doc_id: string;
  file_ids: string[];
  received_on: string;
  given_by: string;
  kind: string;
  text: string;
  transcript: string | null;
  photo_url: string | null;
  facts: Fact[];
}

export interface Unread {
  doc_id: string;
  reason: string;
  may_affect: string[];
}

/** Figures before or after a change. The contract leaves the fields open, so all are optional. */
export interface Figures {
  decision?: Decision;
  safe_amount?: number;
  low_decimals?: number;
  high_decimals?: number;
  result?: FileResult | null;
}

export interface Change {
  file_id: string;
  from: Figures | null;
  to: Figures | null;
  because?: string | null;
}

export interface State {
  id: string;
  desk_id: string;
  day: number;
  assistant_days: number;
  calls_allowed: number;
  calls_used: number;
  reading: string[];
  read: number;
  total: number;
  unread: Unread[];
  files: DeskFile[];
  plan: {
    checks: { check_id: string; start_day: number; back_day: number; why: string }[];
    calls: { person_id: string; why: string }[];
    not_worth_it: { id: string; why: string }[];
  };
  papers: Paper[];
  people: { person_id: string; name: string; file_id: string; known_as: string }[];
  circulars: { from?: string; text?: string; understood?: string }[];
  check_status: Record<string, 'started' | 'back'>;
  history: { at: string; what: string; doc_id: string | null; changes: Change[] }[];
}

export interface Preview {
  circular_id: string;
  understood: string;
  can_apply: boolean;
  refusal: string | null;
  choices: { label: string; changes: PreviewChange[]; week: PreviewWeek | null }[];
  changes: PreviewChange[];
  week: PreviewWeek | null;
}

interface Week {
  checks: string[];
  calls: string[];
}

export interface PreviewWeek {
  before: Week;
  after: Week;
}

export interface PreviewChange {
  file_id: string;
  before: Figures | null;
  after: Figures | null;
}

export interface Call {
  call_id: string;
  link: string;
  messages: { from: string; text: string }[];
  questions_left: number;
  ended: boolean;
}

export const enc = encodeURIComponent;

export async function api<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  const init: RequestInit = { method };
  if (body instanceof FormData) init.body = body;
  else if (body !== undefined) {
    init.body = JSON.stringify(body);
    init.headers = { 'content-type': 'application/json' };
  }
  let res: Response;
  try {
    res = await fetch(path, init);
  } catch {
    throw new Error('The server did not answer. Check the connection and try again.');
  }
  const data = await res.json().catch(() => null);
  if (!res.ok || data === null) {
    throw new Error(data?.error ?? `The server could not do that (${res.status}). Please try again.`);
  }
  return data as T;
}
