// Builds the website for GitHub Pages: copies docs/ to the output folder and fills in
// the mod table and the changelog as plain HTML, so search engines and AI crawlers that
// don't run JavaScript still see them. Also writes sitemap.xml and the mod list in llms.txt.
// Usage: node scripts/build-site.mjs <out-dir>     (GITHUB_TOKEN is used if set)
import fs from 'node:fs'
import path from 'node:path'

const SITE = 'https://crumblecode.github.io/aVIary/'
const INDEX = 'https://raw.githubusercontent.com/CrumbleCode/aVIary-registry/published/index.json'
const RELEASES = 'https://api.github.com/repos/CrumbleCode/aVIary/releases?per_page=4'
const out = process.argv[2]
if (!out) throw new Error('usage: build-site.mjs <out-dir>')
const src = path.join(path.dirname(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1')), '..', 'docs')

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c])
const date = (iso) => new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' })
const getJson = async (url) => {
  const headers = { Accept: 'application/vnd.github+json', 'User-Agent': 'aviary-site-build' }
  if (process.env.GITHUB_TOKEN && url.includes('api.github.com')) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`
  const r = await fetch(url, { headers })
  if (!r.ok) throw new Error(`${url}: ${r.status}`)
  return r.json()
}
const between = (html, name, inner) => {
  const re = new RegExp(`<!-- ${name} -->[\\s\\S]*?<!-- /${name} -->`)
  if (!re.test(html)) throw new Error(`marker ${name} missing`)
  return html.replace(re, `<!-- ${name} -->${inner}<!-- /${name} -->`)
}

fs.rmSync(out, { recursive: true, force: true })
fs.cpSync(src, out, { recursive: true })

const idx = await getJson(INDEX)
const buildNames = Object.fromEntries((idx.builds || []).map((b) => [b.id, b.name]))
const score = (m) => (m.downloads || 0) + 15 * (m.stars || 0)
const mods = [...(idx.mods || [])].sort((a, b) => score(b) - score(a))
const latest = (m) => (m.versions || []).find((v) => v.available !== false) || (m.versions || [])[0] || {}

const rows = mods.map((m) => {
  const v = latest(m)
  const builds = Object.keys(v.builds || {}).map((b) => buildNames[b] || b).join(', ') || '-'
  const img = (m.images || [])[0]
  const pic = img && img.startsWith('https://raw.githubusercontent.com/')
    ? `<img src="${esc(img)}" alt="" loading="lazy" width="34" height="34">`
    : `<span class="ph">${esc((m.name || '?').charAt(0))}</span>`
  return `<tr><td><div class="name">${pic}<div><a href="${esc(m.homepage || '#')}">${esc(m.name)}</a>` +
    (m.kind === 'framework' ? '<span class="tag">framework</span>' : '') +
    `<span class="by">by ${esc(m.author || '?')}${v.version ? ' · ' + esc(v.version) : ''}</span></div></div></td>` +
    `<td>${esc(m.summary?.en || '')}</td><td class="builds">${esc(builds)}</td>` +
    `<td class="open"><a href="open/?mod=${encodeURIComponent(m.id)}">Open in aVIary</a></td></tr>`
}).join('\n')

let releasesHtml = ''
try {
  const rels = (await getJson(RELEASES)).filter((r) => !r.draft && !r.prerelease).slice(0, 3)
  releasesHtml = rels.map((r) => {
    let html = `<div class="rel"><h3>${esc(r.tag_name)} <span>${esc(date(r.published_at))}</span></h3>`
    let inList = false
    for (let line of (r.body || '').split(/\r?\n/)) {
      line = line.replace(/\*\*|`/g, '').trim()
      const bullet = /^[-*] /.test(line)
      if (inList && !bullet) { html += '</ul>'; inList = false }
      if (!line || line.startsWith('#') || /^(Not affiliated|Needs nothing else)/.test(line)) continue
      if (bullet) { if (!inList) { html += '<ul>'; inList = true } html += `<li>${esc(line.slice(2))}</li>` } else html += `<p>${esc(line)}</p>`
    }
    if (inList) html += '</ul>'
    return html + '</div>'
  }).join('\n') + '\n<p class="small"><a href="https://github.com/CrumbleCode/aVIary/releases">All releases on GitHub</a></p>'
} catch (e) {
  console.warn('releases skipped:', e.message)
}

const file = path.join(out, 'index.html')
let html = fs.readFileSync(file, 'utf8')
html = between(html, 'mods', '\n' + rows + '\n')
if (releasesHtml) html = between(html, 'releases', '\n' + releasesHtml + '\n')
html = html.replace('<span class="count mono" id="modCount"></span>', `<span class="count mono" id="modCount">${mods.length} mods</span>`)
fs.writeFileSync(file, html)

const today = new Date().toISOString().slice(0, 10)
fs.writeFileSync(path.join(out, 'sitemap.xml'),
  `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n  <url><loc>${SITE}</loc><lastmod>${today}</lastmod></url>\n</urlset>\n`)

const llms = path.join(out, 'llms.txt')
const list = mods.map((m) => {
  const v = latest(m)
  const builds = Object.keys(v.builds || {}).map((b) => buildNames[b] || b).join(', ')
  return `- [${m.name}](${m.homepage}) by ${m.author}${m.kind === 'framework' ? ' (framework)' : ''}: ${m.summary?.en || ''}${builds ? ` Builds: ${builds}.` : ''}`
}).join('\n')
fs.writeFileSync(llms, fs.readFileSync(llms, 'utf8').replace('<!-- mods -->', `${mods.length} mods as of ${today}:\n\n${list}`))

console.log(`site built: ${mods.length} mods, ${releasesHtml ? 'changelog included' : 'no changelog'}`)
