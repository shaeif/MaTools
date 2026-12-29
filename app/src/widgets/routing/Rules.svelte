<script lang="ts">
  // Windows Firewall's rules: find, switch, add, edit and delete. Those
  // that came with Windows are only switched.
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    addRule,
    builtIn,
    enableRule,
    hasPorts,
    matching,
    newRule,
    readRules,
    removeIdleRules,
    removeRule,
    shown,
    updateRule,
    type Rule,
    type RulesReply,
  } from './rules';

  let {
    busy,
    run,
    onproblem,
  }: {
    busy: boolean;
    run: (change: () => Promise<void>) => Promise<boolean>;
    onproblem: (reason: unknown) => void;
  } = $props();

  /** A PC has hundreds of rules: more than anyone reads at once. */
  const MOST = 150;
  const PROTOCOLS = [256, 6, 17, 1, 58];

  const t = text.routing;
  const client = useServiceClient();
  const service = useServiceState();

  let reply: RulesReply | undefined = $state.raw();
  let search = $state('');
  let direction: '' | Rule['direction'] = $state('');
  let onlyOn = $state(false);
  keep('routing.rule-search', () => search, (kept) => (search = kept));
  keep('routing.rule-direction', () => direction, (kept) => (direction = kept), oneOf('', 'inbound', 'outbound'));
  keep('routing.rules-on', () => onlyOn, (kept) => (onlyOn = kept));
  let editing: Rule | 'new' | undefined = $state.raw();
  let deleting: Rule | undefined = $state.raw();
  let form: Rule = $state(newRule());

  const rules = $derived(reply?.rules);
  const idle = $derived(reply?.idle ?? []);
  const connected = $derived(service.status?.state === 'connected');
  const canChange = $derived(service.canChange && !busy);
  const found = $derived(matching(rules ?? [], search, direction, onlyOn));
  const complete = $derived(
    form.name.trim() !== '' &&
      (form.profiles.domain || form.profiles.private || form.profiles.public),
  );

  $effect(() => {
    if (!connected) return;
    readRules(client).then((next) => (reply = next), onproblem);
  });

  const change = (make: () => Promise<RulesReply>) =>
    run(async () => {
      reply = await make();
    });

  function edit(rule: Rule | 'new') {
    editing = rule;
    deleting = undefined;
    form =
      rule === 'new'
        ? newRule()
        : {
            ...rule,
            profiles: { ...rule.profiles },
            local_ports: shown(rule.local_ports),
            remote_ports: shown(rule.remote_ports),
            local_addresses: shown(rule.local_addresses),
            remote_addresses: shown(rule.remote_addresses),
          };
  }

  /** What was typed, with fields left as they were in Windows' own words. */
  function wanted(from: Rule | 'new'): Rule {
    const rule = $state.snapshot(form) as Rule;
    if (from !== 'new') {
      for (const field of [
        'local_ports',
        'remote_ports',
        'local_addresses',
        'remote_addresses',
      ] as const) {
        if (rule[field] === shown(from[field])) rule[field] = from[field];
      }
    }
    return rule;
  }

  async function save() {
    const from = editing;
    if (!from || !complete) return;
    const rule = wanted(from);
    const saved = await change(() =>
      from === 'new' ? addRule(client, rule) : updateRule(client, from, rule),
    );
    if (saved) editing = undefined;
  }

  const protocolName = (number: number) => t.protocols[number] ?? t.protocol(number);
  const traffic = (rule: Rule) =>
    [
      protocolName(rule.protocol),
      hasPorts(rule.protocol) && shown(rule.local_ports) ? rule.local_ports : '',
    ]
      .filter(Boolean)
      .join(' ');
</script>

<div class="bar">
  <input class="grow" type="search" placeholder={t.find} aria-label={t.find} bind:value={search} />
  <select class="narrow" aria-label={t.direction} bind:value={direction}>
    <option value="">{t.bothDirections}</option>
    <option value="inbound">{t.inbound}</option>
    <option value="outbound">{t.outbound}</option>
  </select>
  <label class="check"><input type="checkbox" bind:checked={onlyOn} />{t.onlyOn}</label>
  <button class="primary" disabled={!canChange || !rules} onclick={() => edit('new')}
    >{t.addRule}</button
  >
</div>

{#if editing}
  <form
    class="form"
    aria-label={editing === 'new' ? t.addRule : t.editRule}
    onsubmit={(event) => {
      event.preventDefault();
      save();
    }}
  >
    <div class="fields">
      <label><span class="caption">{t.name}</span><input bind:value={form.name} /></label>
      <label
        ><span class="caption">{t.action}</span>
        <select bind:value={form.allow}>
          <option value={true}>{t.allow}</option>
          <option value={false}>{t.block}</option>
        </select></label
      >
      <label
        ><span class="caption">{t.direction}</span>
        <select bind:value={form.direction}>
          <option value="inbound">{t.inbound}</option>
          <option value="outbound">{t.outbound}</option>
        </select></label
      >
      <label
        ><span class="caption">{t.protocolLabel}</span>
        <select bind:value={form.protocol}>
          {#each PROTOCOLS.includes(form.protocol) ? PROTOCOLS : [...PROTOCOLS, form.protocol] as number (number)}
            <option value={number}>{protocolName(number)}</option>
          {/each}
        </select></label
      >
      {#if hasPorts(form.protocol)}
        <label
          ><span class="caption">{t.localPorts}</span>
          <input class="mono" placeholder={t.any} bind:value={form.local_ports} /></label
        >
        <label
          ><span class="caption">{t.remotePorts}</span>
          <input class="mono" placeholder={t.any} bind:value={form.remote_ports} /></label
        >
      {/if}
      <label
        ><span class="caption">{t.localAddresses}</span>
        <input class="mono" placeholder={t.any} bind:value={form.local_addresses} /></label
      >
      <label
        ><span class="caption">{t.remoteAddresses}</span>
        <input class="mono" placeholder={t.any} bind:value={form.remote_addresses} /></label
      >
      <label class="wide"
        ><span class="caption">{t.program}</span>
        <input class="mono" placeholder={t.any} bind:value={form.program} /></label
      >
    </div>
    <div class="bar">
      <fieldset class="grow">
        <legend class="visually-hidden">{t.networks}</legend>
        <label class="check"
          ><input type="checkbox" bind:checked={form.profiles.domain} />{t.domain}</label
        >
        <label class="check"
          ><input type="checkbox" bind:checked={form.profiles.private} />{t.private}</label
        >
        <label class="check"
          ><input type="checkbox" bind:checked={form.profiles.public} />{t.public}</label
        >
      </fieldset>
      <button type="button" class="button" onclick={() => (editing = undefined)}>{t.cancel}</button>
      <button type="submit" class="primary" disabled={!canChange || !complete}>{t.save}</button>
    </div>
  </form>
{/if}

{#if idle.length > 0 && !editing}
  <div class="bar">
    <span class="grow quiet">{t.idleRules(idle)}</span>
    <button class="button" disabled={!canChange} onclick={() => change(() => removeIdleRules(client))}
      >{t.removeIdle}</button
    >
  </div>
{/if}

<div class="list">
  {#if rules}
    <table aria-label={t.tabs.rules}>
      <thead>
        <tr>
          <th>{t.on}</th><th>{t.name}</th><th>{t.direction}</th><th>{t.action}</th>
          <th>{t.traffic}</th><th><span class="visually-hidden">{t.actions}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each found.slice(0, MOST) as rule (rule)}
          <tr>
            <td>
              <button
                class="switch"
                role="switch"
                aria-checked={rule.enabled}
                aria-label={rule.name}
                disabled={!canChange}
                onclick={() => change(() => enableRule(client, rule, !rule.enabled))}
                ><span></span></button
              >
            </td>
            <td class="strong cut" title={rule.description || rule.name}>{rule.name}</td>
            <td>{rule.direction === 'inbound' ? t.inbound : t.outbound}</td>
            <td>{rule.allow ? t.allow : t.block}</td>
            <td class="cut" title={traffic(rule)}>{traffic(rule)}</td>
            <td class="actions">
              {#if builtIn(rule)}
                <span class="quiet" title={t.builtInHint}>{t.builtIn}</span>
              {:else}
                <button
                  class="link"
                  disabled={!canChange}
                  aria-label={t.editNamed(rule.name)}
                  onclick={() => edit(rule)}>{t.edit}</button
                >
                <button
                  class="link danger"
                  disabled={!canChange}
                  aria-label={t.deleteNamed(rule.name)}
                  onclick={() => (deleting = rule)}>{t.delete}</button
                >
              {/if}
            </td>
          </tr>
          {#if deleting === rule}
            <tr class="ask">
              <td colspan="6">
                <div class="bar">
                  <span class="grow">{t.deleteRuleAsk(rule.name)}</span>
                  <button class="button" onclick={() => (deleting = undefined)}>{t.cancel}</button>
                  <button
                    class="primary"
                    disabled={!canChange}
                    onclick={async () => {
                      await change(() => removeRule(client, rule));
                      deleting = undefined;
                    }}>{t.deleteYes}</button
                  >
                </div>
              </td>
            </tr>
          {/if}
        {:else}
          <tr><td colspan="6" class="quiet">{t.noRules}</td></tr>
        {/each}
      </tbody>
    </table>
    {#if found.length > MOST}<p class="quiet">{t.moreRules(MOST, found.length)}</p>{/if}
  {:else if connected}
    <p class="quiet">{t.readingRules}</p>
  {/if}
</div>
