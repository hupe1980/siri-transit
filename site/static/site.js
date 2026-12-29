/* No dependencies: the theme toggle, copy buttons, the marker in the page
   outline and documentation search. All of it degrades to nothing useful being lost if the script never runs — the
   theme still follows the system, and every page is reachable from the nav. */

(function () {
  "use strict";

  /* --- theme ------------------------------------------------------------ */

  var root = document.documentElement;
  var toggle = document.getElementById("theme-toggle");

  function systemPrefersDark() {
    return window.matchMedia("(prefers-color-scheme: dark)").matches;
  }

  function apply(theme) {
    root.dataset.theme = theme;
    /* The syntax sheets are picked by media query when no theme is chosen; an
       explicit choice has to override that, so their media is set outright. */
    document.querySelectorAll("link[data-syntax]").forEach(function (link) {
      link.media = link.dataset.syntax === theme ? "all" : "not all";
    });
    try { localStorage.setItem("theme", theme); } catch (e) {}
  }

  if (toggle) {
    toggle.addEventListener("click", function () {
      var current = root.dataset.theme || (systemPrefersDark() ? "dark" : "light");
      apply(current === "dark" ? "light" : "dark");
    });
  }

  /* --- copy buttons ------------------------------------------------------ */

  if (navigator.clipboard) {
    document.querySelectorAll("main pre").forEach(function (pre) {
      var box = document.createElement("div");
      var button = document.createElement("button");
      box.className = "code";
      button.className = "copy";
      button.type = "button";
      button.textContent = "Copy";
      button.addEventListener("click", function () {
        navigator.clipboard.writeText(pre.textContent.trimEnd()).then(function () {
          button.textContent = "Copied";
          setTimeout(function () { button.textContent = "Copy"; }, 1500);
        });
      });
      pre.replaceWith(box);
      box.append(pre, button);
    });
  }

  /* --- page outline ------------------------------------------------------ */

  var links = document.querySelectorAll(".toc a");
  if (links.length && "IntersectionObserver" in window) {
    var seen = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (!entry.isIntersecting) return;
        links.forEach(function (link) {
          link.classList.toggle("is-active", link.hash === "#" + entry.target.id);
        });
      });
    }, { rootMargin: "-80px 0px -70% 0px" });
    document.querySelectorAll(".doc h2[id], .doc h3[id]").forEach(function (h) { seen.observe(h); });
  }

  /* --- search ----------------------------------------------------------- */

  var input = document.querySelector("[data-search]");
  var results = document.querySelector("[data-search-results]");
  if (!input || !results) return;

  var index = null;
  var loading = false;

  function load() {
    if (index || loading) return Promise.resolve();
    loading = true;
    return fetch(input.dataset.index)
      .then(function (r) { return r.json(); })
      .then(function (data) { index = data; })
      .catch(function () { index = []; });
  }

  function escapeHtml(s) {
    return s.replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }

  /* A snippet around the first hit tells a reader why a page matched, which is
     most of what a small index can offer over a plain title list. */
  function snippet(body, word) {
    var at = body.toLowerCase().indexOf(word);
    if (at < 0) return body.slice(0, 110);
    var from = Math.max(0, at - 40);
    return (from > 0 ? "…" : "") + body.slice(from, from + 130).trim() + "…";
  }

  function render(query) {
    results.innerHTML = "";
    if (!query) return;

    /* Every word has to occur; the best place of each counts. */
    var words = query.toLowerCase().split(/\s+/);
    var hits = (index || []).map(function (page) {
      var title = page.t.toLowerCase();
      var desc = (page.d || "").toLowerCase();
      var body = (page.b || "").toLowerCase();
      var least = 100;
      var score = 0;
      words.forEach(function (word) {
        var s = title.indexOf(word) >= 0 ? 60 : desc.indexOf(word) >= 0 ? 30 : body.indexOf(word) >= 0 ? 10 : 0;
        least = Math.min(least, s);
        score += s;
      });
      return { page: page, score: least && score, inBody: least === 10 };
    }).filter(function (h) { return h.score > 0; });

    hits.sort(function (a, b) { return b.score - a.score; });

    if (!hits.length) {
      results.innerHTML = '<li class="search-empty">No matches.</li>';
      return;
    }

    results.innerHTML = hits.slice(0, 8).map(function (h) {
      var p = h.page;
      var why = h.inBody ? snippet(p.b || "", words[0]) : (p.d || "");
      /* Browsers that know text fragments go to the place itself. */
      var place = h.inBody ? "#:~:text=" + encodeURIComponent(words[0]).replace(/-/g, "%2D") : "";
      return '<li><a href="' + p.u + place + '"><strong>' + escapeHtml(p.t) +
             "</strong><span>" + escapeHtml(why) + "</span></a></li>";
    }).join("");
  }

  input.addEventListener("focus", load, { once: true });
  input.addEventListener("input", function () {
    var q = input.value.trim();
    if (!q) { render(""); return; }
    load().then(function () { render(q); });
  });
  document.addEventListener("keydown", function (e) {
    if (e.key !== "/" || e.metaKey || e.ctrlKey || e.altKey || /INPUT|TEXTAREA|SELECT/.test(e.target.tagName)) return;
    e.preventDefault();
    var nav = input.closest("details");
    if (nav) nav.open = true;
    input.focus();
  });
  input.addEventListener("keydown", function (e) {
    if (e.key === "Escape") { input.value = ""; render(""); input.blur(); }
    if (e.key === "ArrowDown") {
      var first = results.querySelector("a");
      if (first) { e.preventDefault(); first.focus(); }
    }
  });
})();

// The documentation nav is a <details>: a disclosure on a phone, always open on
// a wide screen. CSS does this where it can; this covers browsers where a
// closed <details> cannot be forced open from a stylesheet.
(function () {
  var nav = document.querySelector("details.sidebar-nav");
  if (!nav || !window.matchMedia) return;
  var wide = window.matchMedia("(min-width: 60rem)");
  var sync = function () { if (wide.matches) nav.open = true; };
  sync();
  if (wide.addEventListener) wide.addEventListener("change", sync);
})();
