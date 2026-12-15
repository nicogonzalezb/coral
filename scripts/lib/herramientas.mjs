import { chmodSync, copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";

const [, , orden, ...argumentos] = process.argv;

function leerEntrada() {
  return readFileSync(0, "utf8");
}

function terminar(mensaje) {
  process.stderr.write(`${mensaje}\n`);
  process.exit(1);
}

function lineaComoPar(linea) {
  const limpia = linea.replace(/\r$/, "").trim();
  if (limpia === "" || limpia.startsWith("#")) return null;
  const coincidencia = /^(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$/.exec(limpia);
  if (!coincidencia) return null;
  const [, clave, crudo] = coincidencia;
  const comillas = /^(['"])(.*)\1\s*(?:#.*)?$/.exec(crudo);
  const valor = comillas ? comillas[2] : crudo.replace(/\s+#.*$/, "").trim();
  return { clave, valor };
}

function leerEnv(archivo, clave) {
  if (!existsSync(archivo)) return "";
  let encontrado = "";
  for (const linea of readFileSync(archivo, "utf8").split("\n")) {
    const par = lineaComoPar(linea);
    if (par && par.clave === clave) encontrado = par.valor;
  }
  return encontrado;
}

function escribirEnv(archivo) {
  const gestionadas = new Map();
  for (const linea of leerEntrada().split("\n")) {
    if (linea === "") continue;
    const separador = linea.indexOf("=");
    const clave = linea.slice(0, separador);
    const valor = linea.slice(separador + 1);
    if (/['\n\r]/.test(valor)) terminar(`el valor de ${clave} tiene caracteres no permitidos`);
    gestionadas.set(clave, valor);
  }
  const conservadas = [];
  if (existsSync(archivo)) {
    copyFileSync(archivo, `${archivo}.bak`);
    chmodSync(`${archivo}.bak`, 0o600);
    for (const linea of readFileSync(archivo, "utf8").split("\n")) {
      const par = lineaComoPar(linea);
      if (par && !gestionadas.has(par.clave)) conservadas.push(linea.replace(/\r$/, ""));
    }
  }
  const lineas = [...gestionadas].map(([clave, valor]) => `${clave}='${valor}'`);
  writeFileSync(archivo, [...lineas, ...conservadas].join("\n") + "\n", { mode: 0o600 });
  chmodSync(archivo, 0o600);
}

function urlDelEntorno() {
  const texto = process.env.CORAL_URL;
  if (!texto) terminar("falta CORAL_URL");
  return new URL(texto);
}

function campoJson(ruta) {
  let valor = JSON.parse(leerEntrada());
  for (const parte of ruta.split(".")) valor = valor?.[parte];
  if (valor === undefined || valor === null || valor === "") process.exit(1);
  process.stdout.write(String(valor));
}

const ordenes = {
  "env-leer": ([archivo, clave]) => process.stdout.write(leerEnv(archivo, clave)),
  "env-escribir": ([archivo]) => escribirEnv(archivo),
  "clave-secretos-valida": () => {
    const clave = process.env.CORAL_CLAVE ?? "";
    const valida = /^[A-Za-z0-9+/]+={0,2}$/.test(clave) && Buffer.from(clave, "base64").length === 32;
    process.exit(valida ? 0 : 1);
  },
  "url-sin-clave": () => {
    const url = urlDelEntorno();
    url.password = "";
    process.stdout.write(url.toString());
  },
  "url-clave": () => process.stdout.write(decodeURIComponent(urlDelEntorno().password)),
  "url-con-base": ([base]) => {
    const url = urlDelEntorno();
    url.pathname = `/${base}`;
    process.stdout.write(url.toString());
  },
  "url-como-app": () => {
    const url = urlDelEntorno();
    url.username = "coral_app";
    url.password = process.env.CORAL_CLAVE_APP ?? terminar("falta CORAL_CLAVE_APP");
    process.stdout.write(url.toString());
  },
  json: ([ruta]) => campoJson(ruta),
  "clave-api": ([nombre]) => {
    const clave = JSON.parse(leerEntrada()).find((c) => c.name === nombre);
    if (!clave) process.exit(1);
    process.stdout.write(clave.api_key);
  },
  "jwks-asimetricas": () => {
    const claves = (JSON.parse(leerEntrada()).keys ?? []).filter((k) => k.kty === "EC" || k.kty === "RSA");
    process.stdout.write(String(claves.length));
  },
  "proyecto-neon-por-nombre": ([nombre]) => {
    const datos = JSON.parse(leerEntrada());
    const lista = Array.isArray(datos) ? datos : (datos.projects ?? []);
    const iguales = lista.filter((p) => p.name === nombre);
    if (iguales.length > 1) terminar(`hay ${iguales.length} proyectos de Neon llamados '${nombre}': usa --neon-proyecto`);
    if (iguales.length === 1) process.stdout.write(iguales[0].id);
  },
  "org-neon-unica": () => {
    const datos = JSON.parse(leerEntrada());
    const lista = Array.isArray(datos) ? datos : (datos.organizations ?? datos.orgs ?? []);
    if (lista.length > 1) {
      for (const org of lista) process.stderr.write(`    ${org.id}  ${org.name}\n`);
      process.exit(1);
    }
    if (lista.length === 1) process.stdout.write(lista[0].id);
  },
  "usuario-por-correo": ([correo]) => {
    const buscado = correo.toLowerCase();
    const usuario = (JSON.parse(leerEntrada()).users ?? []).find((u) => (u.email ?? "").toLowerCase() === buscado);
    if (!usuario) process.exit(1);
    process.stdout.write(usuario.id);
  },
  "json-correo": ([correo]) => process.stdout.write(JSON.stringify({ email: correo })),
  "json-urls-auth": ([sitio, ...extra]) =>
    process.stdout.write(JSON.stringify({ site_url: sitio, uri_allow_list: [sitio, ...extra].join(",") })),
  "codificar-uri": ([texto]) => process.stdout.write(encodeURIComponent(texto)),
  "fecha-en-horas": ([horas]) => process.stdout.write(new Date(Date.now() + Number(horas) * 3_600_000).toISOString()),
};

const ejecutar = ordenes[orden];
if (!ejecutar) terminar(`orden desconocida: ${orden}`);
ejecutar(argumentos);
