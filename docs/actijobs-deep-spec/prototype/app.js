(function () {
  const DATA = window.PROTOTYPE;
  const state = {
    app: "public",
    view: "journey", // journey | gallery | model | rules
    scenarioId: null,
    stepId: null,
    clusterKey: DATA.model.clusters[0].key,
    query: "",
  };
  const STEP_ACTIONS = {
    "public-apply:home": "Otevře Home (nepřihlášený)",
    "public-apply:search": "Vybere filtry hledání",
    "public-apply:results": "Prohlédne výsledky",
    "public-apply:detail": "Otevře detail nabídky",
    "public-apply:answer": "Napíše odpověď a přiloží soubory",
    "public-apply:sending": "Potvrdí odeslání",
    "public-apply:sent": "Dostane potvrzení",
    "public-account:account": "Otevře Můj účet",
    "public-account:account-contact": "Upraví kontaktní údaje",
    "public-account:account-settings": "Otevře Nastavení účtu",
    "public-account:account-emails": "Nastaví odběr e-mailů",
    "public-account:account-devices": "Spravuje přihlášená zařízení",
    "public-account:account-messages": "Přečte zprávy",
    "public-agent:search": "Vyplní filtry",
    "public-agent:saved-auth": "Chce uložit hledání (nepřihlášený)",
    "public-agent:saved-in": "Pojmenuje a uloží ActiAgenta",
    "public-agent:agents": "Spravuje seznam ActiAgentů",
    "public-history:history": "Otevře Historii odpovědí",
    "public-history:history-detail": "Otevře detail odpovědi",
    "public-history:history-state": "Změní stav náboru",
    "business-register:landing": "Přijde na portál pro firmy",
    "business-register:reg-step": "Zadá stát a IČO",
    "business-register:reg-found": "Ověří firmu v rejstříku",
    "business-register:reg-profile": "Vyplní první inzertní profil",
    "business-register:reg-done": "Dokončí registraci",
    "business-offer:offers": "Otevře seznam nabídek",
    "business-offer:offer-new": "Vytvoří novou nabídku",
    "business-offer:offer-basic": "Vyplní základní údaje",
    "business-offer:offer-ad": "Vybere typ inzerce",
    "business-offer:offer-active": "Spravuje aktivní nabídku",
    "business-buy:buy": "Vybere členství a ActiBony",
    "business-buy:buy-order": "Upraví objednávku",
    "business-buy:buy-summary": "Zkontroluje rekapitulaci",
    "business-buy:buy-offline": "Zaplatí převodem / čeká na platbu",
    "business-answers:answers": "Otevře výpis odpovědí",
    "business-answers:answer-detail": "Otevře odpověď uchazeče",
    "business-answers:answer-process": "Posune uchazeče ve stavu",
    "business-account:account": "Otevře firemní účet",
    "business-account:companies": "Spravuje firmy a subjekty",
    "business-account:membership": "Zkontroluje peněženku a členství",
    "business-account:events": "Vyřídí události",
    "business-account:users": "Spravuje uživatele a práva",
    "admin-tickets:tickets": "Otevře frontu tiketů",
    "admin-tickets:ticket-report": "Projde detail tiketu",
    "admin-tickets:ticket-decision": "Vyplní důvod a potvrdí",
    "admin-tickets:ticket-done": "Dokončí tiket",
    "admin-advertisers:advertisers": "Najde inzerenta",
    "admin-advertisers:advertiser-detail": "Otevře detail inzerenta",
    "admin-advertisers:advertiser-bulk": "Spustí hromadnou akci",
    "admin-ads:admin-ads": "Najde inzerát",
    "admin-ads:admin-ads-block": "Vyplní důvod blokace",
    "admin-ads:admin-ads-result": "Potvrdí blokaci",
    "admin-settings:settings-menu": "Projde levé menu",
    "admin-settings:countries": "Spravuje státy",
    "admin-settings:professions": "Spravuje profese",
    "admin-settings:localization": "Spravuje lokalizace",
    "admin-messages:messages": "Otevře frontu zpráv",
    "admin-messages:message-new": "Založí novou zprávu",
    "admin-messages:message-editor": "Upraví obsah zprávy",
    "admin-messages:message-send": "Odešle zprávu",
    "admin-candidates:candidates": "Otevře výpis uchazečů",
    "admin-candidates:candidates-filter": "Zúží výpis filtrem",
    "admin-candidates:candidates-sort": "Změní řazení výpisu",
    "admin-candidates:candidate-answers": "Otevře odpovědi uchazeče",
    "admin-candidates:candidate-saved": "Zobrazí uložené nabídky",
    "admin-candidates:candidate-agents": "Zobrazí ActiAgenty",
    "admin-accounting:orders": "Otevře objednávky a faktury",
    "admin-accounting:orders-filter": "Filtruje objednávky",
    "admin-accounting:order-state": "Otevře stav objednávky",
    "admin-accounting:account": "Přepne na výpis účtu",
    "admin-accounting:account-window": "Přiřadí transakci k objednávce",
    "admin-accounting:docs": "Vyhledá doklad",
    "admin-accounting:reinvoice": "Převystaví fakturu / vystaví dobropis",
    "admin-promos:promos-list": "Otevře promokódy",
    "admin-promos:promo-create": "Vytvoří nový kód",
    "admin-promos:promo-detail": "Otevře detail kódu",
    "admin-promos:promo-end": "Ukončí kód",
  };
  const stepActionLabel = (scenario, step) => STEP_ACTIONS[`${scenario.id}:${step.id}`] || step.title;
  const esc = (value) =>
    String(value ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");

  function scenariosForApp(appKey) {
    return DATA.scenarios.filter((scenario) => scenario.app === appKey);
  }
  function currentScenario() {
    const list = scenariosForApp(state.app);
    return list.find((scenario) => scenario.id === state.scenarioId) ?? list[0] ?? null;
  }
  function currentStep(scenario) {
    if (!scenario) return null;
    return scenario.steps.find((step) => step.id === state.stepId) ?? scenario.steps[0] ?? null;
  }
  function setApp(appKey) {
    state.app = appKey;
    const list = scenariosForApp(appKey);
    state.scenarioId = list[0]?.id ?? null;
    state.stepId = null;
    state.view = "journey";
    render();
  }
  function selectScenario(id) {
    state.scenarioId = id;
    state.stepId = null;
    state.view = "journey";
    render();
  }
  function selectStep(id) {
    state.stepId = id;
    render();
  }
  function contradictionForStep(step) {
    const all = window.PROTOTYPE_CONTRADICTIONS || [];
    if (!all.length) return [];
    const ids = new Set(step.sourcePages || []);
    return all.filter((item) => ids.has(item.id));
  }

  function allScreens() {
    const items = [];
    for (const scenario of DATA.scenarios) {
      for (const step of scenario.steps) {
        if (!step.screenshot) continue;
        items.push({
          id: `${scenario.id}:${step.id}`,
          app: scenario.app,
          scenarioTitle: scenario.title,
          stepId: step.id,
          title: step.screenTitle || step.title,
          subtitle: step.title,
          summary: step.summary,
          kind: step.kind,
          state: step.state,
          screenshot: step.screenshot,
          alt: step.imageAlt,
          what: step.what || [],
          sourcePages: step.sourcePages || [],
        });
      }
    }
    return items;
  }

  function renderHeader() {
    const tabs = document.getElementById("app-tabs");
    tabs.innerHTML = DATA.apps
      .map((app) => {
        const count = scenariosForApp(app.key).length;
        return `<button class="app-tab${app.key === state.app ? " active" : ""}" data-app="${app.key}">
          ${esc(app.name)} <span class="count">${count || ""}</span>
        </button>`;
      })
      .join("");
    tabs.querySelectorAll("[data-app]").forEach((btn) =>
      btn.addEventListener("click", () => setApp(btn.getAttribute("data-app"))),
    );
    const screenTotal = allScreens().length;
    document.getElementById("screen-count").textContent = String(screenTotal);
    const contradictionData = window.PROTOTYPE_CONTRADICTIONS || [];
    const contradictionCount = document.getElementById("contradiction-count");
    if (contradictionCount) {
      const appContradictions = contradictionData.filter((item) => item.app === state.app).length;
      contradictionCount.textContent = appContradictions ? String(appContradictions) : "";
    }
    document.getElementById("source-summary").textContent = `${DATA.scenarios.length} průběhů · ${screenTotal} obrazových stavů · ${contradictionData.length} rozpracovaných rozporů`;
  }

  function renderSidebar() {
    const list = document.getElementById("scenario-list");
    const scenarios = scenariosForApp(state.app);
    list.innerHTML = scenarios.length
      ? scenarios
          .map(
            (scenario) => `<button class="scenario-btn${state.view === "journey" && scenario.id === currentScenario()?.id ? " active" : ""}" data-scenario="${esc(scenario.id)}">
              <strong>${esc(scenario.title)}</strong>
              <small>${esc(scenario.actor)} · ${(scenario.main || scenario.steps).length} kroků${scenario.steps.length > (scenario.main || scenario.steps).length ? ` · ${scenario.steps.length - (scenario.main || scenario.steps).length} větví` : ""}</small>
            </button>`,
          )
          .join("")
      : `<div class="empty-state" style="padding:14px 8px;text-align:left">Pro tuto aplikaci ještě doplňujeme průběhy.</div>`;
    list.querySelectorAll("[data-scenario]").forEach((btn) =>
      btn.addEventListener("click", () => selectScenario(btn.getAttribute("data-scenario"))),
    );
    document.querySelectorAll(".side-link").forEach((btn) => {
      btn.classList.toggle("active", btn.getAttribute("data-view") === state.view);
      btn.onclick = () => {
        state.view = btn.getAttribute("data-view");
        render();
      };
    });
  }

  function renderJourney(main) {
    const scenario = currentScenario();
    if (!scenario) {
      main.innerHTML = `<div class="empty-state">Pro aplikaci ${esc(state.app)} zatím nemáme průběhy.</div>`;
      return;
    }
    const step = currentStep(scenario);
    const stepById = new Map(scenario.steps.map((item) => [item.id, item]));
    const mainSteps = (scenario.main || scenario.steps.map((item) => item.id))
      .map((id) => stepById.get(id))
      .filter(Boolean);
    const isBranchStep = !mainSteps.some((item) => item.id === step.id);
    const stepIndex = isBranchStep
      ? mainSteps.findIndex((item) => (step.actions || []).some((action) => action.to === item.id) || (step.branches || []).some((branch) => branch.to === item.id))
      : mainSteps.findIndex((item) => item.id === step.id);
    const displayIndex = stepIndex >= 0 ? stepIndex : 0;
    const branchCount = scenario.steps.length - mainSteps.length;
    const branches = (step.branches || []).filter((branch) => stepById.has(branch.to));

    const flowHtml = mainSteps
      .map((item, index) => {
        const target = item.id === step.id ? "" : `data-jump="${esc(item.id)}"`;
        const arrow = index < mainSteps.length - 1 ? `<div class="flow-arrow">→</div>` : "";
        const hasContradiction = contradictionForStep(item).length > 0;
        return `<button class="flow-node${item.id === step.id ? " active" : ""}" ${target}>
            <span class="step-top"><span class="flow-num">${index + 1}</span><span class="step-kind">${esc(item.kind)}</span>${hasContradiction ? `<span class="pill magenta" title="V zadání je rozpor nebo chybějící podklad" style="margin-left:auto;padding:1px 5px;font-size:9px">!</span>` : ""}${!hasContradiction && item.state && item.state !== "—" ? `<span class="pill quiet" style="margin-left:auto;padding:1px 6px;font-size:9px">${esc(item.state)}</span>` : ""}</span>
            <span class="step-title">${esc(stepActionLabel(scenario, item))}</span>
            <span class="step-screen">${esc(item.screenTitle || item.title)}</span>
            <span class="step-desc">${esc(item.summary)}</span>
          </button>${arrow}`;
      })
      .join("");
    const branchHtml = (step.actions || [])
      .filter((action) => action.to && action.to !== step.id && stepById.has(action.to))
      .map((action) => {
        const target = stepById.get(action.to);
        return `<button class="branch-chip" data-jump="${esc(action.to)}">${esc(action.label)} → ${esc(target.title)}</button>`;
      })
      .join("");
    const branchNotes = branches
      .map((branch) => `<div class="rule-item"><span class="dot" style="background:var(--magenta)"></span><span><strong>${esc(branch.label)}</strong>${branch.note ? ` — ${esc(branch.note)}` : ""} <button class="branch-chip" style="margin-left:4px" data-jump="${esc(branch.to)}">Otevřít</button></span></div>`)
      .join("");

    main.innerHTML = `
      <div class="page-head">
        <div>
          <h1>${esc(scenario.title)}</h1>
          <p>${esc(scenario.description)}</p>
        </div>
        <div class="head-meta">
          <span class="pill teal">${esc(DATA.apps.find((a) => a.key === scenario.app)?.name || scenario.app)}</span>
          <span class="pill quiet">${esc(scenario.actor)}</span>
        </div>
      </div>
      <div class="focus-summary">
        <div class="card card-pad">
          <h2>Cíl průběhu</h2>
          <p style="margin:0 0 6px;font-size:12px">${esc(scenario.goal)}</p>
          <p style="margin:0;color:var(--muted);font-size:11.5px"><strong style="color:var(--ink)">Výsledek:</strong> ${esc(scenario.outcome)}</p>
        </div>
        <div class="card card-pad">
          <h2>Co si odnést</h2>
          <div class="rules-list">${(scenario.rules || []).map((rule) => `<div class="rule-item"><span class="dot"></span><span>${esc(rule)}</span></div>`).join("")}</div>
        </div>
      </div>
      <div class="card flow-panel">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:4px">
          <h3 style="margin:0">Hlavní kroky průběhu <span class="pill quiet">${mainSteps.length} kroků${branchCount ? ` · ${branchCount} větví` : ""}</span></h3>
          <span style="font-size:10.5px;color:var(--muted)">Klikni na krok pro detail · vedlejší kroky (modaly, větve) jsou v akcích níže</span>
        </div>
        <div class="flow-track">${flowHtml}</div>
        ${branchHtml ? `<div class="flow-branch-row">${branchHtml}</div>` : ""}
        ${branchNotes ? `<div class="rules-list" style="margin-top:10px">${branchNotes}</div>` : ""}
      </div>
      <div class="detail-grid" style="margin-top:16px">
        <div class="card screenshot-wrap">
          ${step.screenshot
            ? `<img src="${esc(step.screenshot)}" alt="${esc(step.imageAlt || step.screenTitle || step.title)}">`
            : `<div class="empty-state" style="padding:70px 24px"><strong style="display:block;color:var(--ink);margin-bottom:6px">K této obrazovce není v zadání screenshot</strong>${esc(step.summary || "")}<br><span style="font-size:10.5px">Stav zadání: !!DOPLNIT!! / textový popis</span></div>`}
          <div class="screenshot-caption"><span>${esc(step.imageAlt || step.screenTitle)}</span><span>${esc(step.kind)} · ${esc(step.state || "")}</span></div>
        </div>
        <div class="card detail-card">
          <span class="pill teal">${esc(step.kind)}</span>${isBranchStep ? `<span class="pill magenta" style="margin-left:6px">vedlejší krok / větev</span>` : ""}${contradictionForStep(step).length ? `<span class="pill magenta" style="margin-left:6px" title="Text a screenshot se rozcházejí, nebo chybí podklad">rozpor v zadání</span>` : ""}
          <h2 style="margin-top:8px">${esc(isBranchStep ? step.title : stepActionLabel(scenario, step))}</h2>
          <div class="detail-sub">${isBranchStep ? "" : `Obrazovka: ${esc(step.screenTitle || step.title)} · `}${esc(step.state || "")} · ${isBranchStep ? "větev průběhu" : `krok ${displayIndex + 1} z ${mainSteps.length}`}</div>
          <div class="detail-section">
            <h4>Co uživatel vidí</h4>
            <ul>${(step.what || []).map((line) => `<li>${esc(line)}</li>`).join("")}</ul>
          </div>
          <div class="detail-section">
            <h4>Co může uživatel udělat</h4>
            <div class="action-list">
              ${(step.actions || [])
                .map((action) => {
                  const target = action.to && stepById.has(action.to) ? `data-jump="${esc(action.to)}"` : "";
                  return `<button class="action-btn${target ? " primary" : ""}" ${target} title="${esc(action.note || "")}">${esc(action.label)}${action.to && stepById.has(action.to) && action.to !== step.id ? " →" : ""}</button>`;
                })
                .join("") || `<span style="color:var(--muted);font-size:11.5px">Pouze zobrazení stavu.</span>`}
            </div>
          </div>
          ${(step.rules || []).length ? `<div class="detail-section"><h4>Pravidla &amp; validace</h4><div class="rules-list">${step.rules.map((rule) => `<div class="rule-item"><span class="dot"></span><span>${esc(rule)}</span></div>`).join("")}</div></div>` : ""}
          <div class="detail-section">
            <h4>Odkazy na zadání</h4>
            <div class="source-links">${(step.sourcePages || []).map((id) => `<span class="source-link">${esc(id)}</span>`).join("") || `<span class="source-link">—</span>`}</div>
            ${contradictionForStep(step).length ? `<div style="margin-top:8px;font-size:11px;color:var(--magenta)"><strong>Pozor:</strong> k této obrazovce je v zadání rozpor / chybějící podklad — otevři „Rozpory zadání“.</div>` : ""}
          </div>
          <div class="step-nav">
            ${isBranchStep
              ? `<button class="primary" data-jump="${esc(mainSteps[Math.max(0, displayIndex)].id)}">← Zpět na hlavní průběh</button>`
              : `<button ${displayIndex <= 0 ? "disabled" : ""} data-jump="${esc(mainSteps[Math.max(0, displayIndex - 1)].id)}">← Předchozí</button>
                 <button ${displayIndex >= mainSteps.length - 1 ? "disabled" : ""} data-jump="${esc(mainSteps[Math.min(mainSteps.length - 1, displayIndex + 1)].id)}">Další →</button>`}
          </div>
        </div>
      </div>`;
    main.querySelectorAll("[data-jump]").forEach((el) =>
      el.addEventListener("click", () => selectStep(el.getAttribute("data-jump"))),
    );
  }

  function renderGallery(main) {
    const screens = allScreens().filter((screen) => {
      if (screen.app !== state.app) return false;
      const q = state.query.trim().toLowerCase();
      if (!q) return true;
      return [screen.title, screen.subtitle, screen.summary, screen.scenarioTitle, screen.state]
        .join(" ")
        .toLowerCase()
        .includes(q);
    });
    main.innerHTML = `
      <div class="page-head">
        <div>
          <h1>Knihovna obrazovek</h1>
          <p>Skutečné obrazovky a stavy ze zadání pro ${esc(DATA.apps.find((a) => a.key === state.app)?.name)}. Kliknutím otevřeš velký screenshot a poznámky.</p>
        </div>
        <div class="head-meta"><span class="pill teal">${screens.length} obrazovek</span></div>
      </div>
      <div class="gallery-toolbar">
        <input type="search" id="gallery-query" placeholder="Hledat obrazovku, stav nebo text…" value="${esc(state.query)}">
      </div>
      ${screens.length ? `<div class="gallery-grid">${screens.map((screen) => `<button class="screen-card" data-screen="${esc(screen.id)}">
        <div class="screen-thumb"><img src="${esc(screen.screenshot)}" alt="${esc(screen.alt || screen.title)}" loading="lazy"></div>
        <div class="screen-card-body"><strong>${esc(screen.title)}</strong><small>${esc(screen.kind)} · ${esc(screen.state || "")} · ${esc(screen.scenarioTitle)}</small><small style="margin-top:5px">${esc(screen.summary)}</small></div>
      </button>`).join("")}</div>` : `<div class="empty-state">Žádná obrazovka neodpovídá hledání.</div>`}`;
    const input = document.getElementById("gallery-query");
    input.addEventListener("input", () => {
      state.query = input.value;
      renderGallery(main);
      const next = document.getElementById("gallery-query");
      if (next) {
        next.focus();
        next.setSelectionRange(next.value.length, next.value.length);
      }
    });
    main.querySelectorAll("[data-screen]").forEach((btn) =>
      btn.addEventListener("click", () => {
        const screen = allScreens().find((item) => item.id === btn.getAttribute("data-screen"));
        if (!screen) return;
        openModal(`
          <h2>${esc(screen.title)}</h2>
          <div style="display:grid;grid-template-columns:minmax(0,1.1fr) minmax(0,.9fr);gap:16px;align-items:start">
            <div style="background:#eef2f3;border:1px solid var(--line);border-radius:8px;overflow:auto;max-height:76vh"><img src="${esc(screen.screenshot)}" alt="${esc(screen.alt || screen.title)}" style="width:100%;display:block"></div>
            <div>
              <div class="head-meta" style="margin-bottom:10px"><span class="pill teal">${esc(screen.kind)}</span><span class="pill quiet">${esc(screen.state || "")}</span></div>
              <p style="font-size:12px;margin-top:0">${esc(screen.summary)}</p>
              ${screen.what?.length ? `<div class="detail-section"><h4>Co uživatel vidí</h4><ul>${screen.what.map((line) => `<li>${esc(line)}</li>`).join("")}</ul></div>` : ""}
              <div class="detail-section"><h4>Odkazy na zadání</h4><div class="source-links">${(screen.sourcePages || []).map((id) => `<span class="source-link">${esc(id)}</span>`).join("") || "—"}</div></div>
            </div>
          </div>
        `);
      }),
    );
  }

  function renderModel(main) {
    const cluster = DATA.model.clusters.find((item) => item.key === state.clusterKey) ?? DATA.model.clusters[0];
    const relations = DATA.model.relations.filter(
      (rel) => cluster.entities.some((entity) => entity.name === rel[0]) || cluster.entities.some((entity) => entity.name === rel[1]),
    );
    main.innerHTML = `
      <div class="page-head">
        <div>
          <h1>Datový model po doménách</h1>
          <p>Místo jednoho nepřehledného pole entit jsou vztahy rozdělené podle toho, jak spolu v aplikaci souvisí. Klikni na doménu vlevo.</p>
        </div>
        <div class="head-meta"><span class="pill teal">${DATA.model.clusters.length} domén</span><span class="pill quiet">${DATA.model.entities?.length ?? DATA.model.clusters.reduce((n, c) => n + c.entities.length, 0)} entit</span></div>
      </div>
      <div class="model-layout">
        <div class="model-clusters">
          ${DATA.model.clusters.map((item) => `<button class="cluster-btn${item.key === cluster.key ? " active" : ""}" data-cluster="${esc(item.key)}">
            <strong>${esc(item.title)}</strong><small>${esc(item.hint)} · ${item.entities.length} entity</small>
          </button>`).join("")}
        </div>
        <div>
          <div class="card card-pad" style="margin-bottom:12px">
            <h2>${esc(cluster.title)}</h2>
            <p style="margin:0;color:var(--muted);font-size:11.5px">${esc(cluster.hint)}</p>
          </div>
          <div class="entity-grid">
            ${cluster.entities.map((entity) => `<div class="entity-card">
              <span class="entity-tag">${esc(cluster.title)}</span>
              <h3>${esc(entity.name)}</h3>
              <div style="font-size:10.5px;color:var(--muted)">${esc(entity.note || "")}</div>
              <ul>${(entity.fields || []).map((field) => `<li>${esc(field)}</li>`).join("")}</ul>
            </div>`).join("")}
          </div>
          ${relations.length ? `<div class="card card-pad relations" style="margin-top:14px"><h2>Vazby v doméně</h2>${relations.map((rel) => `<div class="relation-row"><span class="rel-node">${esc(rel[0])}</span><span class="rel-arrow">${esc(rel[2])}</span><span class="rel-node">${esc(rel[1])}</span><span class="rel-label">${esc(rel[3])}</span></div>`).join("")}</div>` : ""}
        </div>
      </div>`;
    main.querySelectorAll("[data-cluster]").forEach((btn) =>
      btn.addEventListener("click", () => {
        state.clusterKey = btn.getAttribute("data-cluster");
        render();
      }),
    );
  }

  function renderRules(main) {
    const scenarios = scenariosForApp(state.app);
    const rows = [];
    for (const scenario of scenarios) {
      for (const step of scenario.steps) {
        for (const rule of step.rules || []) {
          rows.push({ scenario: scenario.title, step: step.title, rule });
        }
      }
    }
    for (const scenario of scenarios) {
      for (const rule of scenario.rules || []) rows.push({ scenario: scenario.title, step: "Průřezové pravidlo", rule });
    }
    const unique = [];
    const seen = new Set();
    for (const row of rows) {
      if (seen.has(row.rule)) continue;
      seen.add(row.rule);
      unique.push(row);
    }
    main.innerHTML = `
      <div class="page-head">
        <div>
          <h1>Pravidla, validace a stavy</h1>
          <p>Všechna pravidla z poznámek pro ${esc(DATA.apps.find((a) => a.key === state.app)?.name)}, seskupená podle průběhu a kroku.</p>
        </div>
        <div class="head-meta"><span class="pill teal">${unique.length} pravidel</span></div>
      </div>
      <div class="card card-pad">
        <div class="rules-list">
          ${unique.map((row) => `<div class="rule-item"><span class="dot"></span><span><strong>${esc(row.step)}</strong> <span style="color:var(--muted)">· ${esc(row.scenario)}</span><br>${esc(row.rule)}</span></div>`).join("") || `<div class="empty-state">Zatím žádná pravidla.</div>`}
        </div>
      </div>`;
  }

  function formatNoteText(text) {
    const lines = String(text || "").split(/\r?\n/);
    let html = "";
    let inList = false;
    const inline = (line) => esc(line).replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    for (const raw of lines) {
      const line = raw.trim();
      if (/^[-*]\s+/.test(line)) {
        if (!inList) {
          html += "<ul style=\"margin:4px 0 8px;padding-left:18px\">";
          inList = true;
        }
        html += `<li style="margin:3px 0">${inline(line.replace(/^[-*]\s+/, ""))}</li>`;
      } else {
        if (inList) {
          html += "</ul>";
          inList = false;
        }
        if (line) html += `<p style="margin:4px 0">${inline(line)}</p>`;
      }
    }
    if (inList) html += "</ul>";
    return html;
  }

  function renderContradictions(main) {
    const all = window.PROTOTYPE_CONTRADICTIONS || [];
    const items = all.filter((item) => item.app === state.app);
    main.innerHTML = `
      <div class="page-head">
        <div>
          <h1>Rozpory, nejasnosti a chybějící podklady</h1>
          <p>Místa, kde se text zadání rozchází se screenshoty, nebo kde obrazový podklad úplně chybí. Před implementací je potřeba rozhodnout.</p>
        </div>
        <div class="head-meta"><span class="pill magenta">${items.length} položek</span></div>
      </div>
      ${items.length ? `<div class="rules-list">${items.map((item) => `<div class="card card-pad">
        <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin-bottom:6px"><span class="pill magenta">${esc(DATA.apps.find((a) => a.key === item.app)?.name || item.app)}</span><strong style="font-size:12px">${esc(item.title)}</strong><span class="pill quiet">${esc(item.id)}</span></div>
        <div style="font-size:11.5px;line-height:1.5">${formatNoteText(item.text)}</div>
        <div class="source-links" style="margin-top:8px"><span class="source-link">${esc(item.url)}</span></div>
      </div>`).join("")}</div>` : `<div class="empty-state">Pro tuto aplikaci zatím nejsou zpracované poznámky s rozpory.</div>`}`;
  }

  function renderTooling(main) {
    const items = window.PROTOTYPE_TOOLING || [];
    main.innerHTML = `
      <div class="page-head">
        <div>
          <h1>Co potřebuje Atrium Brief workspace</h1>
          <p>Požadavky na tooling odvozené z analýzy zadání a toho, co v aktuálním Brief workspace chybí nebo je nepřehledné.</p>
        </div>
        <div class="head-meta"><span class="pill teal">${items.length} oblastí</span></div>
      </div>
      <div class="rules-list">
        ${items.map((item) => `<div class="card card-pad">
          <div style="display:flex;align-items:center;gap:8px;margin-bottom:6px"><span class="pill ${item.priority === "P0" ? "magenta" : "teal"}">${esc(item.priority)}</span><strong style="font-size:13px">${esc(item.title)}</strong></div>
          <p style="margin:0 0 8px;font-size:11.5px;color:var(--muted)">${esc(item.why)}</p>
          <ul style="margin:0;padding-left:17px;font-size:11.5px">${item.needs.map((line) => `<li style="margin:3px 0">${esc(line)}</li>`).join("")}</ul>
        </div>`).join("")}
      </div>`;
  }

  function openModal(html) {
    document.getElementById("modal-content").innerHTML = html;
    document.getElementById("modal-backdrop").hidden = false;
  }
  function closeModal() {
    document.getElementById("modal-backdrop").hidden = true;
    document.getElementById("modal-content").innerHTML = "";
  }

  function render() {
    renderHeader();
    renderSidebar();
    const main = document.getElementById("main");
    if (state.view === "gallery") renderGallery(main);
    else if (state.view === "model") renderModel(main);
    else if (state.view === "rules") renderRules(main);
    else if (state.view === "contradictions") renderContradictions(main);
    else if (state.view === "tooling") renderTooling(main);
    else renderJourney(main);
    window.scrollTo({ top: 0, behavior: "instant" });
  }

  document.getElementById("modal-close").addEventListener("click", closeModal);
  document.getElementById("modal-backdrop").addEventListener("click", (event) => {
    if (event.target === event.currentTarget) closeModal();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") closeModal();
    if (state.view !== "journey") return;
    const scenario = currentScenario();
    if (!scenario) return;
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      const stepById = new Map(scenario.steps.map((item) => [item.id, item]));
      const mainSteps = (scenario.main || scenario.steps.map((item) => item.id)).map((id) => stepById.get(id)).filter(Boolean);
      const current = currentStep(scenario);
      const index = mainSteps.findIndex((step) => step.id === current?.id);
      if (index < 0) {
        state.stepId = mainSteps[0]?.id ?? null;
      } else {
        const next = event.key === "ArrowRight" ? Math.min(mainSteps.length - 1, index + 1) : Math.max(0, index - 1);
        state.stepId = mainSteps[next].id;
      }
      render();
    }
  });
  state.scenarioId = scenariosForApp(state.app)[0]?.id ?? null;
  render();
})();
