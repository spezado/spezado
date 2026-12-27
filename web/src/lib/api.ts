// SPDX-License-Identifier: AGPL-3.0-or-later
// The client of spezado's API, typed from api/openapi.json, with the token of this device – or, on a server, the cookie of
// whoever signed in, which the browser sends by itself.

import { createClient, type Middleware } from "@kernoid/sdk/openapi";
import type { components, paths } from "./api-types";

export type Schemas = components["schemas"];

const TOKEN = "spezado.token";
/** What a change made with the cookie of a session has to carry: no other site can send it. */
const OWN = "kernoid-csrf";

/** The token of this device, if it is paired; kept in this browser only. */
export function token(): string | null {
  try {
    return localStorage.getItem(TOKEN);
  } catch {
    return null;
  }
}

export function setToken(value: string | null): void {
  try {
    if (value === null) localStorage.removeItem(TOKEN);
    else localStorage.setItem(TOKEN, value);
  } catch {
    // A browser that keeps nothing pairs again next time.
  }
}

const authorise: Middleware = {
  onRequest({ request }) {
    const current = token();
    if (current) request.headers.set("Authorization", `Bearer ${current}`);
    request.headers.set(OWN, "1");
    return request;
  },
};

export const api = createClient<paths>({ baseUrl: "" });
api.use(authorise);

/** What went wrong in an answer: its `error`, or the status. */
export function problem(error: unknown, response: Response): string {
  const text = (error as { error?: string } | undefined)?.error;
  return text ?? `${response.status} ${response.statusText}`;
}

/** Calls `changed` whenever the books change, until the returned function is called. */
export function onChange(changed: (books: string) => void): () => void {
  const current = token();
  const source = new EventSource(current ? `/api/v1/events?token=${encodeURIComponent(current)}` : "/api/v1/events");
  source.addEventListener("changed", (event) => {
    const data = JSON.parse((event as MessageEvent<string>).data) as { books: string };
    changed(data.books);
  });
  return () => source.close();
}

/** Signs out of a server: here, and – where it says how – at the provider. */
export async function signOut(): Promise<void> {
  const response = await fetch("/auth/logout", { method: "POST", headers: { [OWN]: "1" } });
  const body = (await response.json().catch(() => null)) as { next?: string } | null;
  location.assign(body?.next ?? "/");
}

/** Sends a file to the API as it is; returns the answer's JSON or what went wrong. */
export async function upload<T>(path: string, file: Blob): Promise<{ data: T | null; failure: string | null }> {
  const headers: Record<string, string> = { "Content-Type": "application/octet-stream", [OWN]: "1" };
  const current = token();
  if (current) headers.Authorization = `Bearer ${current}`;
  const response = await fetch(path, { method: "POST", headers, body: file });
  const body = (await response.json().catch(() => null)) as (T & { error?: string }) | null;
  if (!response.ok) return { data: null, failure: body?.error ?? `${response.status} ${response.statusText}` };
  return { data: body, failure: null };
}

/** Fetches a file from the API and hands it to the browser to save; returns what went wrong. */
export async function download(path: string, name: string): Promise<string | null> {
  const current = token();
  const response = await fetch(path, { headers: current ? { Authorization: `Bearer ${current}` } : {} });
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as { error?: string } | null;
    return body?.error ?? `${response.status} ${response.statusText}`;
  }
  save(await response.blob(), name);
  return null;
}

/** Hands bytes to the browser to save under a name. */
export function save(blob: Blob, name: string): void {
  const url = URL.createObjectURL(blob);
  const link = Object.assign(document.createElement("a"), { href: url, download: name });
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
