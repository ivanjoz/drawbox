<script lang="ts">
  import type { EditorController } from '../editor.svelte';
  import { tr } from '../i18n.svelte';
  import { theme, toggleTheme } from '../theme.svelte';
  import Icon from './Icon.svelte';

  let { ctl }: { ctl: EditorController } = $props();

  const dark = $derived(theme.mode === 'dark');
</script>

<footer class="bottom">
  <div class="zoom">
    <button
      title={tr({ es: 'Alejar (Ctrl+-)', en: 'Zoom out (Ctrl+-)' })}
      aria-label={tr({ es: 'Alejar', en: 'Zoom out' })}
      onclick={() => ctl.act((e) => e.zoom_out())}><Icon name="minus" /></button
    >
    <button class="pct" title={tr({ es: 'Restablecer zoom (Ctrl+0)', en: 'Reset zoom (Ctrl+0)' })} onclick={() => ctl.act((e) => e.set_zoom(1))}
      >{Math.round(ctl.zoom * 100)}%</button
    >
    <button
      title={tr({ es: 'Acercar (Ctrl++)', en: 'Zoom in (Ctrl++)' })}
      aria-label={tr({ es: 'Acercar', en: 'Zoom in' })}
      onclick={() => ctl.act((e) => e.zoom_in())}><Icon name="plus" /></button
    >
    <button
      title={tr({ es: 'Ajustar a la vista (Shift+1)', en: 'Fit view (Shift+1)' })}
      aria-label={tr({ es: 'Ajustar a la vista', en: 'Fit view' })}
      onclick={() => ctl.act((e) => e.fit_view(48))}><Icon name="fit" /></button
    >
    <button
      class="theme"
      title={dark
        ? tr({ es: 'Modo claro (Alt+Shift+D)', en: 'Light mode (Alt+Shift+D)' })
        : tr({ es: 'Modo oscuro (Alt+Shift+D)', en: 'Dark mode (Alt+Shift+D)' })}
      aria-label={tr({ es: 'Modo oscuro', en: 'Dark mode' })}
      aria-pressed={dark}
      onclick={toggleTheme}><Icon name={dark ? 'sun' : 'moon'} /></button
    >
  </div>
</footer>

<style>
  .bottom {
    position: sticky;
    bottom: 0;
    padding: 10px var(--sidebar-pad-right, 12px) 10px 12px;
    background: var(--db-panel);
    border-top: 1px solid var(--db-divider);
  }
  .zoom {
    display: flex;
    gap: 4px;
  }
  /* Icon buttons are fixed-width; the zoom percentage takes what is left. */
  button {
    flex: 0 0 34px;
    min-width: 0;
    height: 30px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--db-border);
    border-radius: 7px;
    background: var(--db-surface);
    color: var(--db-text);
    cursor: pointer;
    font-size: 12px;
  }
  button:hover:not(:disabled) {
    background: var(--db-hover);
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .pct {
    flex: 1 1 auto;
    font-variant-numeric: tabular-nums;
  }
  /* Set apart from the zoom group. */
  .theme {
    margin-left: 4px;
  }
</style>
