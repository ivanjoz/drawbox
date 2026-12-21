<!--
  Bilingual text: <T es="Guardar" en="Save" /> renders the active language.
-->
<script lang="ts">
  import { i18n } from '../i18n.svelte';

  let { es, en }: { es: string; en: string } = $props();
</script>

{i18n.lang === 'es' ? es : en}
