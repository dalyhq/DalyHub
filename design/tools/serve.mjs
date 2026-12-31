// Раздача макетов без кэша: http://localhost:4300 (bun design/tools/serve.mjs)
import { resolve, dirname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
Bun.serve({
  port: 4300, hostname: "127.0.0.1",
  async fetch(req) {
    let path = normalize(decodeURIComponent(new URL(req.url).pathname));
    if (path.includes("..")) return new Response("Нельзя", { status: 403 });
    let file = Bun.file(join(root, path.endsWith("/") ? path + "index.html" : path));
    if (!(await file.exists()) && !path.endsWith("/") && await Bun.file(join(root, path, "index.html")).exists()) return Response.redirect(path + "/", 302);
    return (await file.exists()) ? new Response(file, { headers: { "cache-control": "no-store" } }) : new Response("Не найдено", { status: 404 });
  },
});
console.log("Макеты: http://localhost:4300");
