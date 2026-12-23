// Types for request-rules.mjs, the rules the admin API and `npm run requests` share.
export type Kind = "feature" | "problem";
export type Status = "new" | "planned" | "building" | "shipped" | "declined";
export type Source = "email" | "app_store" | "google_play" | "us" | "other";
export type View = "open" | "shipped" | "declined" | "all";
type Body = Record<string, unknown>;

export const KINDS: readonly Kind[];
export const STATUSES: readonly Status[];
export const PLATFORMS: readonly ("desktop" | "android" | "ios" | "web")[];
export const SOURCES: readonly Source[];
export const VIEWS: Record<View, readonly Status[]>;

export class RuleError extends Error {
  readonly code: string;
  readonly field?: string;
  constructor(code: string, message: string, field?: string);
}

export function text(body: Body, name: string, label: string, max: number, required?: boolean): string | undefined;
export function choice<T extends string>(body: Body, name: string, label: string, options: readonly T[]): T | undefined;
export function platformList(value: unknown): string | undefined;
export function parseId(value: unknown): number | null;
export function askFields(body: Body): {
  source: Source;
  name: string;
  contact: string;
  appVersion: string;
  words: string;
  askedAt: string;
};
export function newRequest(body: Body): { title: string; kind: Kind; status: Status; details: string; platforms: string };
export function requestChanges(body: Body, current: object): [column: string, value: string][];
export function changeDetail(id: number, changes: [string, string][]): string;
export function listQuery(query: { view?: string; kind?: string; q?: string }): {
  view: View;
  statuses: readonly Status[];
  kind: string;
  q: string;
  like: string;
  order: string;
};
