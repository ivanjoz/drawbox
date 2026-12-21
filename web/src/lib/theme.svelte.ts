/**
 * Light / dark theme of the editor UI and canvas.
 *
 * The editor root carries `data-theme`, which switches the `--db-*` CSS
 * variables (see DrawBoxEditor.svelte), and the canvas draws through the
 * matching `Palette` (canvas/themeColors.ts). Documents are unaffected: their
 * colours are always stored as the light-theme values.
 */

export type Theme = 'light' | 'dark';

const STORAGE_KEY = 'drawbox_theme';

/** The theme picked with the toggle; light until the user changes it. */
function initialTheme(): Theme {
  try {
    if (localStorage.getItem(STORAGE_KEY) === 'dark') return 'dark';
  } catch {
    // No storage (SSR, privacy mode): light.
  }
  return 'light';
}

export const theme = $state({ mode: initialTheme() });

export function setTheme(mode: Theme) {
  theme.mode = mode;
  try {
    localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // Not persisted; the choice still applies to this session.
  }
}

export function toggleTheme() {
  setTheme(theme.mode === 'dark' ? 'light' : 'dark');
}
