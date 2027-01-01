<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
<!-- The trade tax multiplier of the municipality by the time it applies, changed from a date on – and, where one is below
     what the law allows, what that means and what to do. With `notice`, that alone. -->
<script lang="ts">
  import { api, problem, type Schemas } from "./api";
  import { date } from "./format";
  import { app, t } from "./state.svelte";

  let { notice = false }: { notice?: boolean } = $props();

  let view = $state<Schemas["TradeTaxView"] | null>(null);
  let form = $state<{ from: string; subject: boolean; multiplier: number | null } | null>(null);
  let failure = $state<string | null>(null);

  $effect(() => {
    const books = app.books;
    void app.version;
    if (!books) return;
    api.GET("/api/v1/books/{books}/trade-tax", { params: { path: { books } } }).then(({ data }) => (view = data ?? null));
  });

  const tooLow = $derived((view?.periods ?? []).filter((period) => period.too_low_from));
  /** The least multiplier on a day: the last set on or before it. */
  const leastOn = (day: string) => (view?.least ?? []).findLast((least) => least.from <= day)?.multiplier ?? view?.least?.[0]?.multiplier ?? 1;

  /** A text with what stands in braces filled in. */
  const fill = (text: string, values: Record<string, string | number>) => text.replace(/\{(\w+)\}/g, (_, name: string) => String(values[name]));

  /** Offers the day from which the multiplier has to change, if there is one, else the first of the year shown. */
  function change() {
    failure = null;
    const first = view?.periods?.[0]?.from ?? "";
    const year = `${app.year}-01-01`;
    form = {
      from: tooLow[0]?.too_low_from ?? (year < first ? first : year),
      subject: view?.multiplier != null || tooLow.length > 0,
      multiplier: null,
    };
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!app.books || !form) return;
    failure = null;
    const result = await api.PUT("/api/v1/books/{books}/trade-tax", {
      params: { path: { books: app.books } },
      body: { from: form.from, multiplier: form.subject ? form.multiplier : null },
    });
    if (!result.response.ok) return void (failure = problem(result.error, result.response));
    form = null;
    app.version++;
  }
</script>

{#each tooLow as period (period.from)}
  <p class="error" role="alert">
    {fill(t("multiplierTooLow"), {
      multiplier: period.multiplier ?? 0,
      from: date(period.too_low_from ?? "", app.lang),
      least: leastOn(period.too_low_from ?? ""),
    })}
    {#if notice}<a href="#/taxes">{t("multiplierWhere")}</a>{/if}
  </p>
{/each}
{#if view && !notice}
  <div class="panel">
    <h2>{t("tradeTaxMultiplier")}</h2>
    <table>
      <tbody>
        {#each view.periods ?? [] as period (period.from)}
          <tr>
            <td>{period.to ? `${date(period.from, app.lang)} – ${date(period.to, app.lang)}` : `${t("since")} ${date(period.from, app.lang)}`}</td>
            <td class="number">{period.multiplier == null ? t("noTradeTax") : `${period.multiplier} %`}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if form}
      <form onsubmit={submit}>
        <label>{t("validFrom")} <input type="date" bind:value={form.from} required /></label>
        <label class="check"><input type="checkbox" bind:checked={form.subject} /> {t("subjectToTradeTax")}</label>
        {#if form.subject}
          <label>{fill(t("multiplierPercent"), { least: leastOn(form.from) })}
            <input type="number" step="1" min={leastOn(form.from)} bind:value={form.multiplier} required />
          </label>
        {/if}
        <p class="muted">{t("multiplierHint")}</p>
        {#if failure}<p class="error" role="alert">{failure}</p>{/if}
        <div class="row-actions">
          <button type="button" class="quiet" onclick={() => (form = null)}>{t("cancel")}</button>
          <button type="submit">{t("apply")}</button>
        </div>
      </form>
    {:else}
      <div class="row-actions"><button class="quiet" onclick={change}>{t("change")}</button></div>
    {/if}
  </div>
{/if}

<style>
  .check { display: flex; align-items: center; gap: 0.4rem; margin-block: 0.5rem; }
  .check input { width: auto; }
</style>
