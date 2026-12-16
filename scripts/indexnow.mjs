// Tells search engines that support IndexNow (Bing, DuckDuckGo through Bing, Yandex, Seznam) which pages are new
// or changed. Sends only the public addresses from sitemap.xml. Google doesn't take part in IndexNow.
// Usage: node scripts/indexnow.mjs <site-dir> [--all]     (default: pages changed in the last two days)
import fs from 'node:fs'
import path from 'node:path'

const KEY = 'f23c592ad5c01ecb6d50dc06047e5811'
const dir = process.argv[2]
const since = new Date(Date.now() - 2 * 864e5).toISOString().slice(0, 10)
const xml = fs.readFileSync(path.join(dir, 'sitemap.xml'), 'utf8')
const urlList = [...xml.matchAll(/<loc>([^<]+)<\/loc>(?:<lastmod>([^<]+)<\/lastmod>)?/g)]
  .filter(([, , mod]) => process.argv.includes('--all') || (mod && mod >= since)).map(([, loc]) => loc)
const r = await fetch('https://api.indexnow.org/indexnow', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json; charset=utf-8' },
  body: JSON.stringify({ host: 'aviary.at', key: KEY, urlList }),
})
console.log(`IndexNow: ${urlList.length} pages, status ${r.status}`)
