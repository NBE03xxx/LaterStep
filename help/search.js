"use strict";
const byId = id => document.getElementById(id);
const articles = [...document.querySelectorAll("article")];
const query = byId("query");
const nav = document.querySelector("nav");
const main = document.querySelector("main");
const title = page => page.querySelector("h1").textContent;
const topic = page => page.dataset.route.split("/")[1];
const fold = text => text.normalize("NFKC").toLowerCase().replace(/[ァ-ヶ]/g,
  ch => String.fromCharCode(ch.charCodeAt(0) - 96));
const corpus = new Map(articles.map(page => [page, fold(page.innerText || page.textContent)]));
let pages, current, ja;
function search() {
  const words = fold(query.value).trim().split(/\s+/);
  nav.replaceChildren();
  for (const page of pages) {
    if (!words.every(word => corpus.get(page).includes(word))) continue;
    const link = document.createElement("a");
    link.href = "#" + page.dataset.route;
    link.textContent = title(page);
    if (topic(page).startsWith("settings-") || topic(page) === "pins") link.className = "sub";
    if (page === current) link.setAttribute("aria-current", "page");
    nav.append(link);
  }
  const n = nav.childElementCount;
  byId("count").textContent = !words[0] ? (ja ? "目次" : "Contents") :
    n ? (ja ? n + " 件" : n + (n === 1 ? " result" : " results")) :
    (ja ? "見つかりません。短い言葉でお試しください。" : "No results. Try a shorter phrase.");
}
function theme(dark) {
  document.documentElement.classList.toggle("dark", dark);
  byId("mode").textContent = dark ? (ja ? "ライトに切替" : "Use light") : (ja ? "ダークに切替" : "Use dark");
}
function show() {
  const [language, key, mode] = (location.hash.slice(1) || document.documentElement.dataset.start || "").split("/");
  ja = language ? language !== "en" : !navigator.language.startsWith("en");
  const lang = ja ? "ja" : "en";
  document.documentElement.lang = lang;
  pages = articles.filter(p => p.lang === lang);
  current = pages.find(p => topic(p) === key) || pages[0];
  articles.forEach(p => p.hidden = p !== current);
  const index = pages.indexOf(current);
  for (const [id, page] of [["prev",pages[index-1]],["next",pages[index+1]]]) {
    const link = byId(id);
    link.hidden = !page;
    if (page) {
      link.href = "#" + page.dataset.route;
      link.textContent = id === "prev" ? "← " + title(page) : title(page) + " →";
    }
  }
  byId("brand").textContent = ja ? "LaterStep ヘルプ" : "LaterStep Help";
  document.title = title(current) + " | " + byId("brand").textContent;
  byId("brand").href = "#" + lang + "/home";
  byId("lang").hreflang = ja ? "en" : "ja";
  byId("lang").href = "#" + byId("lang").hreflang + "/" + topic(current);
  byId("lang").textContent = ja ? "English" : "日本語";
  query.placeholder = ja ? "ヘルプを検索" : "Search help";
  query.setAttribute("aria-label", query.placeholder);
  query.value = "";
  search();
  theme(mode ? mode === "dark" : document.documentElement.classList.contains("dark"));
  if (mode) history.replaceState(null, "", "#" + current.dataset.route);
  nav.querySelector("[aria-current]").scrollIntoView({block:"nearest"});
  window.scrollTo(0,0);
}
byId("mode").onclick = () => theme(!document.documentElement.classList.contains("dark"));
query.oninput = search;
query.onkeydown = event => {
  if (event.isComposing || event.keyCode === 229) return;
  if (event.key === "Enter") nav.firstElementChild?.click();
};
nav.onclick = e => {
  if (e.target.hash === "#" + current.dataset.route) {
    query.value = "";
    search();
    window.scrollTo(0,0);
  }
};
window.onhashchange = () => {show(); main.focus({preventScroll:true});};
theme(matchMedia("(prefers-color-scheme: dark)").matches);
show();
