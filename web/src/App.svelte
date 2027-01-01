<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
<!-- The frame: pairing first, then setting up books, then the pages – read again whenever the books change. -->
<script lang="ts">
  import { api, onChange, problem, setToken, signOut, token, type Schemas } from "./lib/api";
  import { date } from "./lib/format";
  import { app, go, lastBooks, setLang, showBooks, setTheme, t, type Page, type Theme } from "./lib/state.svelte";
  import Accounts from "./pages/Accounts.svelte";
  import Bank from "./pages/Bank.svelte";
  import Book from "./pages/Book.svelte";
  import Closing from "./pages/Closing.svelte";
  import Contacts from "./pages/Contacts.svelte";
  import Assets from "./pages/Assets.svelte";
  import Documents from "./pages/Documents.svelte";
  import Invoices from "./pages/Invoices.svelte";
  import Journal from "./pages/Journal.svelte";
  import Overview from "./pages/Overview.svelte";
  import Payroll from "./pages/Payroll.svelte";
  import Taxes from "./pages/Taxes.svelte";
  import Pair from "./pages/Pair.svelte";
  import Reports from "./pages/Reports.svelte";
  import Review from "./pages/Review.svelte";
  import SetUp from "./pages/SetUp.svelte";

  const code = new URLSearchParams(location.hash.slice(1)).get("pair") ?? "";
  // On a server people sign in; elsewhere this device pairs. Unknown until the API has said.
  let server = $state<boolean | null>(null);
  let paired = $state(token() !== null && !code);
  let adding = $state(false);
  const entered = $derived(server === null ? false : server ? app.person !== null : paired);
  let books = $state<Schemas["BooksSummary"][] | null>(null);
  let failure = $state<string | null>(null);

  async function meet() {
    try {
      const { data, error, response } = await api.GET("/api/v1/session");
      failure = data ? null : problem(error, response);
      if (!data) return;
      app.person = data.person ?? null;
      server = data.server;
    } catch {
      failure = t("offline");
    }
  }
  meet();

  async function load() {
    try {
      const { data, error, response } = await api.GET("/api/v1/books");
      if (response.status === 401) {
        if (server) app.person = null;
        else setToken(null);
        paired = false;
        return;
      }
      failure = data ? null : problem(error, response);
      books = data ?? null;
      const shown = app.books ?? lastBooks();
      showBooks(data?.find((b) => b.id === shown) ?? data?.[0] ?? null);
    } catch {
      failure = t("offline");
    }
  }

  $effect(() => {
    if (!entered) return;
    load();
    return onChange(() => {
      app.version += 1;
      load();
    });
  });

  const pages: Page[] = ["overview", "journal", "bank", "documents", "invoices", "contacts", "accounts", "assets", "payroll", "taxes", "reports", "review", "closing"];
  const owner = $derived(books?.find((b) => b.id === app.books)?.owner_name ?? "");

  function choose(event: Event & { currentTarget: HTMLSelectElement }) {
    const chosen = event.currentTarget.value;
    if (chosen === "") adding = true;
    else showBooks(books?.find((b) => b.id === chosen) ?? null);
    event.currentTarget.value = app.books ?? "";
  }

  async function added() {
    const before = new Set(books?.map((b) => b.id));
    await load();
    showBooks(books?.find((b) => !before.has(b.id)) ?? books?.find((b) => b.id === app.books) ?? null);
    adding = false;
  }
</script>

{#if server === null}
  {#if failure}<p class="wrap error" role="alert">{failure}</p>{/if}
{:else if !entered && server}
  <section class="wrap sign-in">
    <h1>{t("signInTitle")}</h1>
    <p>{t("signInText")}</p>
    <p><a class="book" href="/auth/login?next=/">{t("signIn")}</a></p>
  </section>
{:else if !entered}
  <Pair {code} onpaired={() => (paired = true)} />
{:else if books && (books.length === 0 || adding)}
  <SetUp onsetup={added} oncancel={books.length ? () => (adding = false) : undefined} />
{:else}
  <header>
    <div class="wrap bar">
      <a class="brand" href="#/overview" aria-label="spezado">
        <img class="on-light" src="/spezado-lockup-on-light.svg" alt="spezado" height="36" />
        <img class="on-dark" src="/spezado-lockup-on-dark.svg" alt="spezado" height="36" />
      </a>
      {#if books && (books.length > 1 || server)}
        <select class="owner" aria-label={t("books")} value={app.books} onchange={choose}>
          {#each books as one (one.id)}<option value={one.id}>{one.owner_name ?? one.id}</option>{/each}
          <option value="">{t("newBooks")}</option>
        </select>
      {:else}
        <span class="owner">{owner}</span>
      {/if}
      <nav aria-label="spezado">
        {#each pages as page (page)}
          <a href={`#/${page}`} aria-current={app.page === page ? "page" : undefined} onclick={() => go(page)}>{t(page)}</a>
        {/each}
      </nav>
      {#if app.rights !== "read"}<a class="book" href="#/book" onclick={() => go("book")}>+ {t("book")}</a>{/if}
      <div class="tools">
        {#if app.person}<span class="muted">{app.person.name}</span> <button class="quiet" onclick={signOut}>{t("signOut")}</button>{/if}
        <label class="year">{t("year")} <input type="number" bind:value={app.year} min="2000" max="2099" /></label>
        <button class="quiet" onclick={() => setLang(app.lang === "de" ? "en" : "de")}>{t("language")}</button>
        <label class="theme">
          <span class="visually-hidden">{t("theme")}</span>
          <select value={app.theme} onchange={(e) => setTheme((e.currentTarget as HTMLSelectElement).value as Theme)} aria-label={t("theme")}>
            <option value="auto">{t("auto")}</option>
            <option value="light">{t("light")}</option>
            <option value="dark">{t("dark")}</option>
          </select>
        </label>
      </div>
    </div>
  </header>
  <main>
    {#if failure}<p class="wrap error" role="alert">{failure}</p>{/if}
    {#if app.heldBack.length}
      <div class="wrap">
        <div class="ahead" role="alert">
          <p><strong>{t("heldBack")}</strong></p>
          <ul>
            {#each app.heldBack as held (held.name + held.until + held.events)}
              <li>{held.name}: {held.events} {held.events === 1 ? t("heldBackEntry") : t("heldBackEntries")}, {held.until ? `${t("heldBackUntil")} ${date(held.until, app.lang)}` : t("heldBackNever")}</li>
            {/each}
          </ul>
          <p>{t("heldBackHelp")}</p>
        </div>
      </div>
    {/if}
    {#if app.page === "journal"}<Journal />
    {:else if app.page === "book"}<Book />
    {:else if app.page === "bank"}<Bank />
    {:else if app.page === "documents"}<Documents />
    {:else if app.page === "invoices"}<Invoices />
    {:else if app.page === "accounts"}<Accounts />
    {:else if app.page === "reports"}<Reports />
    {:else if app.page === "review"}<Review />
    {:else if app.page === "closing"}<Closing />
    {:else if app.page === "contacts"}<Contacts />
    {:else if app.page === "assets"}<Assets />
    {:else if app.page === "payroll"}<Payroll />
    {:else if app.page === "taxes"}<Taxes />
    {:else}<Overview />{/if}
  </main>
{/if}
<footer class="wrap"><a href="/licenses.txt" target="_blank" rel="noopener">{t("licences")}</a></footer>

<style>
  header { border-bottom: 1px solid var(--line); background: var(--surface); margin-bottom: 1.5rem; }
  .bar { display: flex; align-items: center; gap: 1.5rem; flex-wrap: wrap; padding-block: 0.75rem; }
  .sign-in { padding-top: 2.5rem; }
  .brand { display: flex; }
  .owner { font-family: var(--serif); color: var(--muted); }
  nav { display: flex; gap: 1rem; flex-wrap: wrap; }
  .book { background: var(--accent); color: var(--on-accent); padding: 0.35rem 0.8rem; border-radius: 6px; text-decoration: none; }
  nav a { color: var(--text); text-decoration: none; padding: 0.2rem 0; border-bottom: 2px solid transparent; }
  nav a[aria-current="page"] { border-bottom-color: var(--accent); color: var(--accent); }
  .tools { margin-left: auto; display: flex; gap: 0.75rem; align-items: center; }
  .year { display: flex; flex-direction: row; align-items: center; gap: 0.4rem; }
  .year input { width: 5.5rem; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .ahead { border: 1px solid var(--error); border-left-width: 4px; border-radius: 6px; padding: 0.25rem 1rem; margin-bottom: 1.5rem; }
  main { padding-bottom: 3rem; }
  footer { padding-block: 1rem 2rem; font-size: 0.85rem; }
  footer a { color: var(--muted); }
</style>
