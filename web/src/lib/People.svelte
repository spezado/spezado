<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
<!-- On a server: who may do what in the books, for whoever manages them – letting people in who have signed in
     before, changing what they may do, taking them out. -->
<script lang="ts">
  import { api, problem, type Schemas } from "./api";
  import { app, t } from "./state.svelte";

  let people = $state<Schemas["PersonView"][]>([]);
  let form = $state({ person: "", rights: "write" });
  let failure = $state<string | null>(null);

  $effect(() => {
    const books = app.books;
    void app.version;
    if (books) read(books);
  });

  async function read(books: string) {
    const { data, error, response } = await api.GET("/api/v1/books/{books}/people", { params: { path: { books } } });
    people = data ?? [];
    failure = data ? null : problem(error, response);
  }

  async function letIn(person: string, rights: string): Promise<boolean> {
    const books = app.books;
    if (!books) return false;
    const { error, response } = await api.PUT("/api/v1/books/{books}/people", { params: { path: { books } }, body: { person, rights } });
    await read(books);
    if (!response.ok) failure = problem(error, response);
    return response.ok;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (await letIn(form.person, form.rights)) form.person = "";
  }

  async function takeOut(person: Schemas["PersonView"]) {
    const books = app.books;
    if (!books || !confirm(`${t("takeOutConfirm")} ${person.name}`)) return;
    const { error, response } = await api.DELETE("/api/v1/books/{books}/people/{account}", { params: { path: { books, account: person.account } } });
    await read(books);
    if (!response.ok) failure = problem(error, response);
  }
</script>

{#snippet options()}
  <option value="read">{t("mayRead")}</option>
  <option value="write">{t("mayWrite")}</option>
  <option value="manage">{t("mayManage")}</option>
{/snippet}

<h2>{t("people")}</h2>
{#if failure}<p class="error" role="alert">{failure}</p>{/if}
<table>
  <tbody>
    {#each people as person (person.account)}
      <tr>
        <td>{person.name}</td>
        <td class="muted">{person.address ?? ""}</td>
        <td>
          <select aria-label={`${t("rights")}: ${person.name}`} value={person.rights} onchange={(e) => letIn(person.account, e.currentTarget.value)}>
            {@render options()}
          </select>
        </td>
        <td><button class="quiet" onclick={() => takeOut(person)}>{t("takeOut")}</button></td>
      </tr>
    {/each}
  </tbody>
</table>
<form onsubmit={submit}>
  <label>{t("personAddress")} <input bind:value={form.person} required autocomplete="off" /></label>
  <label>{t("rights")} <select bind:value={form.rights}>{@render options()}</select></label>
  <div class="row-actions"><button type="submit">{t("letIn")}</button></div>
</form>
<p class="muted">{t("letInHint")}</p>
