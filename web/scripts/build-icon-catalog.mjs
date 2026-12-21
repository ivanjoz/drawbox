// Regenerates src/lib/icons/catalog.ts: the built-in icon set shown by the
// Icons tool before (or without) an online search. Icons come from Tabler
// Icons (MIT) through the public Iconify API, so the editor works offline.
//
//   node scripts/build-icon-catalog.mjs
//
// Each entry: [tabler name, English label, extra search keywords (Spanish)].

import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const PREFIX = 'tabler';

const CATEGORIES = [
  ['People', [
    ['user', 'User', 'usuario persona cliente'],
    ['users', 'Users', 'usuarios personas equipo grupo'],
    ['users-group', 'Team', 'equipo grupo personas'],
    ['user-circle', 'Account', 'cuenta perfil usuario'],
    ['user-shield', 'Admin', 'administrador admin seguridad'],
    ['user-cog', 'Operator', 'operador soporte configuracion'],
    ['user-check', 'Verified user', 'usuario verificado aprobado'],
    ['id-badge-2', 'Employee', 'empleado credencial gafete'],
  ]],
  ['Devices', [
    ['device-laptop', 'Laptop', 'portatil computadora notebook'],
    ['device-desktop', 'Desktop', 'computadora pc escritorio monitor'],
    ['device-mobile', 'Phone', 'celular movil telefono smartphone'],
    ['device-tablet', 'Tablet', 'tableta ipad'],
    ['device-watch', 'Watch', 'reloj smartwatch'],
    ['device-tv', 'TV', 'television pantalla'],
    ['printer', 'Printer', 'impresora'],
    ['scan', 'Scanner', 'escaner lector'],
    ['barcode', 'Barcode', 'codigo de barras'],
    ['qrcode', 'QR code', 'codigo qr'],
    ['cpu', 'CPU', 'procesador chip hardware'],
    ['device-sd-card', 'Storage card', 'memoria tarjeta'],
  ]],
  ['Servers & data', [
    ['database', 'Database', 'base de datos bd db sql'],
    ['database-export', 'DB export', 'base de datos exportar'],
    ['database-import', 'DB import', 'base de datos importar'],
    ['server', 'Server', 'servidor'],
    ['server-2', 'Servers', 'servidores rack'],
    ['stack-2', 'Stack', 'capas pila'],
    ['file', 'File', 'archivo documento'],
    ['file-text', 'Document', 'documento texto archivo'],
    ['files', 'Files', 'archivos documentos'],
    ['file-spreadsheet', 'Spreadsheet', 'hoja de calculo excel'],
    ['folder', 'Folder', 'carpeta directorio'],
    ['archive', 'Archive', 'archivo historico caja'],
    ['table', 'Table', 'tabla'],
    ['chart-bar', 'Bar chart', 'grafico barras reporte'],
    ['chart-pie', 'Pie chart', 'grafico torta pastel'],
    ['chart-line', 'Line chart', 'grafico lineas tendencia'],
    ['report-analytics', 'Analytics', 'analitica reporte dashboard'],
  ]],
  ['Cloud & network', [
    ['cloud', 'Cloud', 'nube'],
    ['cloud-upload', 'Upload', 'nube subir carga'],
    ['cloud-download', 'Download', 'nube bajar descarga'],
    ['cloud-computing', 'Cloud computing', 'nube computacion'],
    ['cloud-lock', 'Private cloud', 'nube privada segura'],
    ['world', 'Internet', 'internet web mundo global'],
    ['world-www', 'Website', 'sitio web pagina'],
    ['network', 'Network', 'red'],
    ['router', 'Router', 'enrutador'],
    ['wifi', 'Wi-Fi', 'wifi inalambrico'],
    ['antenna', 'Antenna', 'antena senal'],
    ['topology-star-3', 'Topology', 'topologia red nodos'],
    ['sitemap', 'Hierarchy', 'jerarquia organigrama arbol'],
    ['api', 'API', 'api servicio endpoint'],
    ['webhook', 'Webhook', 'webhook evento'],
    ['plug-connected', 'Integration', 'integracion conector'],
    ['load-balancer', 'Load balancer', 'balanceador de carga'],
    ['arrows-exchange', 'Exchange', 'intercambio sincronizacion'],
  ]],
  ['Security', [
    ['lock', 'Lock', 'candado seguridad bloqueado'],
    ['lock-open', 'Unlocked', 'candado abierto'],
    ['key', 'Key', 'llave clave'],
    ['shield', 'Shield', 'escudo seguridad'],
    ['shield-check', 'Protected', 'protegido seguro'],
    ['fingerprint', 'Fingerprint', 'huella biometrico'],
    ['certificate', 'Certificate', 'certificado'],
    ['flame', 'Firewall', 'cortafuegos fuego'],
    ['alert-triangle', 'Warning', 'alerta advertencia'],
    ['eye', 'Monitoring', 'monitoreo ver ojo'],
  ]],
  ['Communication', [
    ['mail', 'Email', 'correo email'],
    ['message', 'Message', 'mensaje chat'],
    ['messages', 'Chat', 'conversacion chat mensajes'],
    ['bell', 'Notification', 'notificacion campana alerta'],
    ['phone', 'Call', 'llamada telefono'],
    ['send', 'Send', 'enviar'],
    ['speakerphone', 'Announcement', 'anuncio marketing'],
    ['calendar', 'Calendar', 'calendario fecha agenda'],
    ['clock', 'Clock', 'reloj tiempo hora'],
  ]],
  ['Business', [
    ['building', 'Company', 'empresa edificio oficina'],
    ['building-store', 'Store', 'tienda local comercio'],
    ['building-warehouse', 'Warehouse', 'almacen bodega deposito'],
    ['building-bank', 'Bank', 'banco'],
    ['building-factory-2', 'Factory', 'fabrica planta'],
    ['home', 'Home', 'casa hogar inicio'],
    ['shopping-cart', 'Cart', 'carrito compra'],
    ['credit-card', 'Card payment', 'tarjeta pago'],
    ['cash', 'Cash', 'efectivo dinero'],
    ['receipt', 'Invoice', 'factura recibo boleta'],
    ['truck', 'Truck', 'camion transporte envio logistica'],
    ['package', 'Package', 'paquete caja producto'],
    ['briefcase', 'Business', 'negocio maletin'],
    ['clipboard-list', 'Checklist', 'lista tareas'],
    ['coin', 'Coin', 'moneda'],
    ['plant-2', 'Agriculture', 'agricultura planta cultivo campo'],
  ]],
  ['Software', [
    ['code', 'Code', 'codigo programacion'],
    ['terminal-2', 'Terminal', 'consola terminal'],
    ['app-window', 'Application', 'aplicacion ventana app'],
    ['browser', 'Browser', 'navegador'],
    ['git-branch', 'Git branch', 'rama git'],
    ['settings', 'Settings', 'configuracion ajustes engranaje'],
    ['bolt', 'Event', 'evento rayo rapido'],
    ['robot', 'Bot', 'robot bot automatizacion'],
    ['brain', 'AI', 'inteligencia artificial ia cerebro'],
    ['sparkles', 'Magic', 'magia ia'],
    ['search', 'Search', 'buscar busqueda'],
    ['filter', 'Filter', 'filtro'],
    ['refresh', 'Sync', 'sincronizar actualizar'],
    ['history', 'History', 'historial'],
    ['check', 'Check', 'ok correcto'],
    ['circle-check', 'Done', 'listo completado'],
    ['x', 'Close', 'cerrar error'],
    ['help-circle', 'Help', 'ayuda pregunta'],
  ]],
  ['Brands', [
    ['brand-aws', 'AWS', 'amazon nube'],
    ['brand-azure', 'Azure', 'microsoft nube'],
    ['brand-google', 'Google', 'google gcp nube'],
    ['brand-docker', 'Docker', 'contenedor'],
    ['brand-github', 'GitHub', 'repositorio'],
    ['brand-gitlab', 'GitLab', 'repositorio'],
    ['brand-python', 'Python', 'lenguaje'],
    ['brand-javascript', 'JavaScript', 'lenguaje js'],
    ['brand-typescript', 'TypeScript', 'lenguaje ts'],
    ['brand-golang', 'Go', 'golang lenguaje'],
    ['brand-rust', 'Rust', 'lenguaje'],
    ['brand-react', 'React', 'frontend'],
    ['brand-svelte', 'Svelte', 'frontend'],
    ['brand-vue', 'Vue', 'frontend'],
    ['brand-mysql', 'MySQL', 'base de datos'],
    ['brand-mongodb', 'MongoDB', 'base de datos'],
    ['brand-openai', 'OpenAI', 'ia chatgpt'],
    ['brand-slack', 'Slack', 'chat'],
    ['brand-whatsapp', 'WhatsApp', 'chat mensajeria'],
    ['brand-windows', 'Windows', 'microsoft sistema'],
    ['brand-apple', 'Apple', 'ios mac'],
    ['brand-android', 'Android', 'movil'],
  ]],
];

const names = CATEGORIES.flatMap(([, icons]) => icons.map(([n]) => n));
const res = await fetch(`https://api.iconify.design/${PREFIX}.json?icons=${names.join(',')}`);
if (!res.ok) throw new Error(`Iconify API: HTTP ${res.status}`);
const data = await res.json();
if (data.not_found?.length) {
  console.error(`Not found in ${PREFIX}: ${data.not_found.join(', ')}`);
  process.exit(1);
}

const lines = [];
for (const [title, icons] of CATEGORIES) {
  lines.push(`  {\n    title: ${JSON.stringify(title)},\n    icons: [`);
  for (const [name, label, keywords] of icons) {
    const icon = data.icons[name] ?? data.icons[data.aliases?.[name]?.parent];
    const w = icon.width ?? data.width ?? 24;
    const h = icon.height ?? data.height ?? 24;
    const def = { id: `${PREFIX}:${name}`, label, keywords, width: w, height: h, body: icon.body };
    lines.push(`      ${JSON.stringify(def)},`);
  }
  lines.push('    ],\n  },');
}

const out = `// Generated by scripts/build-icon-catalog.mjs — do not edit by hand.
// Tabler Icons (MIT, https://tabler.io/icons), fetched through the Iconify API.

import type { IconCategory } from '../iconify';

export const CATALOG: IconCategory[] = [
${lines.join('\n')}
];
`;
const target = fileURLToPath(new URL('../src/lib/icons/catalog.ts', import.meta.url));
writeFileSync(target, out);
console.log(`Wrote ${names.length} icons to ${target}`);
