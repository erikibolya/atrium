# Atrium Capture — before installation / před instalací

Private testing only · Pouze pro soukromé testování

## English

**Use a private browser profile.** You can capture and annotate offline without pairing.
Close sensitive content first. **Annotations leave the original pixels visible** in the
uploaded or exported screenshot or silent tab video.

### Why the browser asks for access

- At installation, `tabs` allows access to tab titles and URLs. `activeTab` gives temporary
  access after you click the toolbar icon. `sidePanel` displays the controls; `scripting`
  reads viewport details and adds the editor or trace listeners. Sites can load the
  overlay assets; there is no always-on content script.
- `tabCapture` and `debugger` are required at installation. Confirm the target each time.
  Video may request `offscreen` for a hidden recorder. Only a confirmed diagnostic trace
  (alone or with video) attaches the debugger, which can inspect sensitive tab activity.
- `storage` keeps local data; `alarms` schedules retries. HTTP(S) site access is optional.
  **Connect** requests access to the chosen server beyond its configured base path.

### What can leave your device

- **Trace:** console messages, network methods, filtered URLs, status and timing,
  navigation, click targets and keypress times. Key values, headers, cookies and bodies
  are excluded as dedicated fields. Their contents can still appear in logs or pixels.
  Text filters mask recognized patterns only. Review the trace, URLs, titles, IDs,
  notes and every frame for personal data and secrets before sending or sharing.
- **Connect:** use a trusted HTTPS server (HTTP only on loopback) and a dedicated
  project-scoped token. The extension saves it before verification, even if verification
  fails. It checks server health, then uses the token to request identity and projects.
  The saved profile includes the public token ID, scopes and project roles.
  API requests omit cookies and reject redirects.
- **Send to Atrium** submits the original media and/or filtered trace to the selected
  project with page URL/title, viewport, media details, annotations, summary and any
  task link. Eligible failures can retry automatically with the panel closed or after
  reconnecting to the same server, account and project. **Remove from queue** keeps the
  draft. Cancelling cannot recall data already sent.
- **Search** sends the query in the request URL to Atrium. Keep sensitive data
  out of searches. Task actions can send IDs, title, description, acceptance criteria,
  priority, role and approved text. Loading discussions requests comments on the
  selected task or round. Sending a comment shares its text and any reply reference
  with Atrium. The panel keeps discussions and unfinished task forms in memory.
  Server copies remain after the panel closes. Video previews can be
  requested from the server. Optional AI questions and documentation requests go to
  Atrium and can share the screenshot and project context with its configured model.

### Local copies and deletion

Drafts, traces, queue, pairing and receipts persist in the browser profile
(`chrome.storage.local` and IndexedDB); session storage helps recover active work.
After the recorder confirms that sharing has stopped, a video can finish saving
locally even if you close the panel or the recorded tab. Use **Cancel** to
discard a pending recording. Saving a recording does not send it to Atrium.
Local storage is no credential vault. Screenshot drafts can retain unfiltered text.
Successful upload removes the unchanged draft and attempts media cleanup. The last
10 receipts across connections can retain URLs, titles, timestamps, server, account,
project, capture, round and task references and media details.

**Back up before sending or discarding.** Both unencrypted exports cover all visible
drafts, including queued ones, and exclude pairing settings and the queue. Review ZIP
contains original media and cannot be imported. Importable JSON may retain destination
IDs and omit missing videos or clips over 2 MiB. Verify files before relying on them.
Import adds local drafts without sending them.

**Disconnect** clears the token and profile, keeps the server URL and attempts to
release site access. Check browser permissions and revoke the token in Atrium separately.
Removing server access blocks new requests and triggers disconnection. Disconnecting
reveals all local drafts. Confirm **Discard** for one or **Settings → Clear local drafts**
for all drafts, media and queues across connections. This leaves pairing and receipts
intact. Remove the extension to clear remaining extension data. Delete downloads and
backups separately. Ask the operator about server and model access, retention and deletion.

## Česky

**Používejte vlastní profil prohlížeče.** Snímky i poznámky můžete pořizovat offline bez
spárování. Citlivý obsah předem zavřete. **Anotace nezakryjí původní obraz** v odeslaném
ani exportovaném snímku nebo videu z karty. Video je bez zvuku.

### Proč rozšíření žádá o oprávnění

- Při instalaci získá přes `tabs` přístup k názvům a adresám karet. `activeTab` dočasně
  zpřístupní kartu po kliknutí na ikonu. `sidePanel` zobrazí ovládání, `scripting` zjistí
  údaje o viditelné oblasti a vloží editor nebo sledování akcí pro stopu. Weby mohou načíst
  soubory editoru. Rozšíření nespouští na všech stránkách trvale běžící skript.
- `tabCapture` a `debugger` jsou povinné už při instalaci. Pokaždé ověřte cílovou kartu.
  Video může vyžádat `offscreen` pro skrytý záznam. Ladicí nástroj má přístup k citlivým
  aktivitám karty. Připojí se až po potvrzení diagnostické stopy, samostatně či s videem.
- `storage` ukládá místní data, `alarms` plánuje další pokusy o odeslání. Přístup k webům
  HTTP(S) je volitelný. **Připojit** žádá o přístup k vybranému serveru i mimo zadanou cestu.

### Co může opustit zařízení

- **Stopa:** zprávy konzole, síťové metody, filtrované adresy, stav a časování požadavků,
  navigace, cíle kliknutí a časy stisků kláves. Hodnoty kláves, hlavičky, cookies ani těla
  zpráv nemají vlastní pole. Jejich obsah se může objevit v konzoli či obrazu. Filtry
  skryjí jen rozpoznané vzory. Před sdílením zkontrolujte stopu, adresy, názvy,
  identifikátory, poznámky i celé video kvůli osobním údajům a tajným informacím.
- **Připojit:** použijte důvěryhodný server HTTPS (HTTP jen na místní smyčce) a samostatný
  token omezený na projekt. Uloží se před ověřením a může zůstat i po jeho selhání.
  Rozšíření ověří dostupnost serveru a s tokenem načte identitu a projekty. Profil
  uchovává také veřejné ID tokenu, jeho oprávnění a role v projektech. Požadavky
  na API neposílají cookies a odmítají přesměrování.
- **Odeslat do Atria** předá vybranému projektu původní média nebo filtrovanou stopu,
  případně obojí, včetně adresy a názvu stránky, údajů o zobrazení a médiích, anotací,
  shrnutí a případného odkazu na úkol. Po některých chybách se odeslání automaticky
  opakuje i se zavřeným panelem nebo po návratu ke stejnému serveru, účtu a projektu.
  **Odebrat z fronty** zachová koncept. Zrušení nestáhne zpět již odeslaná data.
- **Hledat** posílá dotaz v adrese požadavku do Atria. Vynechte citlivé údaje.
  Při práci s úkoly se podle akce odesílají identifikátory, název, popis, kritéria
  přijetí, priorita, role a schválený text. Načtení diskuse vyžádá komentáře
  vybraného úkolu či kola. Při odeslání komentáře předáte Atriu text i případný
  odkaz na původní komentář. Panel drží diskuse a rozepsané formuláře úkolů
  v paměti. Zavřením panelu se kopie na serveru nesmažou.
  Ze serveru lze vyžádat náhled videa. Volitelné dotazy na AI a žádosti o dokumentaci
  jdou do Atria, které může snímek a kontext projektu sdílet s nastaveným modelem.

### Místní kopie a mazání

Koncepty, stopy, fronta, párování a potvrzení o odeslání zůstávají v profilu i po restartu
(`chrome.storage.local` a IndexedDB). Úložiště relace pomáhá obnovit rozpracovanou práci.
Po potvrzeném ukončení sdílení se video může uložit místně i po zavření panelu
nebo nahrávané karty. Rozpracovaný záznam zahodíte tlačítkem **Zrušit**.
Samotné uložení záznamu video do Atria neodešle.
Místní úložiště není trezor. Koncept snímku může obsahovat nefiltrovaný text. Po úspěšném
odeslání rozšíření odstraní nezměněný koncept a pokusí se smazat média. Posledních 10
potvrzení napříč připojeními může obsahovat adresy, názvy, časy, údaje o médiích a odkazy
na server, účet, projekt, záznam, kolo a úkol.

**Před odesláním či smazáním si ověřte zálohu.** Oba nešifrované exporty zahrnují všechny
viditelné koncepty včetně čekajících, bez nastavení připojení a samotné fronty. ZIP obsahuje
původní média a nelze jej importovat. JSON může zachovat identifikátory cíle a vynechat
nedostupná videa nebo videa nad 2 MiB. Import JSON přidá místní koncepty bez odeslání.

**Odpojit** smaže token a údaje o účtu, ponechá adresu serveru a pokusí se odebrat přístup.
Zkontrolujte oprávnění v prohlížeči a token zvlášť zneplatněte v Atriu. Odebrání přístupu
k serveru blokuje nové požadavky a spustí odpojení. Po odpojení uvidíte všechny místní
koncepty. Jednotlivě potvrďte **Zahodit**, hromadně **Nastavení → Vymazat místní koncepty**.
Hromadné mazání zahrnuje média a fronty všech připojení, zachová párování a potvrzení.
Zbývající data rozšíření odstraníte odinstalací. Stažené soubory a zálohy smažte zvlášť.
Přístup k datům, dobu uchování a výmaz na serveru i u modelu ověřte s provozovatelem.

## Internal release checklist — draft awaiting owner review

- [ ] Compare the packaged manifest, warnings, exposed assets and EN/CS notices in each
      target browser. Verify denial, target changes, debugger detach and recorder cleanup.
- [ ] With synthetic data, inspect actual requests, trace fields, original media, ZIP and
      JSON, including residual secrets, missing media, task actions and AI destinations.
- [ ] Verify failed pairing, grant removal, restart, offline retries, cancellation, receipt
      limits, cross-account visibility and deletion in both local stores and after uninstall.
- [ ] Confirm operator contact, recipients, model policy, backups, retention and deletion.
      Publish the reviewed notice before installation and record owner approval before release.
