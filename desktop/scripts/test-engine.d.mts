export function setup(): void;
export function ask(request: { method: string; budget?: unknown; params?: unknown; steps?: unknown }): Promise<unknown>;
export function pending(): Promise<void>[];
export function askSync(request: { method: string; budget?: unknown; params?: unknown; steps?: unknown }): unknown;
