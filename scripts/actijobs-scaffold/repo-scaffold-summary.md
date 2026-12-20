# ActiJobs – repo scaffold snapshot (Atrium Brief v2 generator input)

- **Generated:** 2026-12-20
- **Repo:** `D:\dev\ActiJobs` (read-only extraction; no build/restore/run)
- **Branch / HEAD:** `feat/profession-publish-lock` / `091a5a6d3ea8d0322ea585d361c03613ae6d684e`
- **Working tree observed:** pre-existing modifications `Business.Server/wwwroot/css/app.min.css`, untracked `docs/prototypes/` (incl. `docs/prototypes/nakup-sluzeb/`). Nothing in `D:\dev\ActiJobs` was modified.
- **Full machine-readable output:** `scripts/actijobs-scaffold/repo-scaffold.json` (~281 KB, valid JSON, compact one-line array items).

## Counts

| Area | Count |
|---|---|
| Projects (csproj, excl. `Blazor/Au - Backup...`) | 33 |
| Controllers (Public/Business/Admin/Shared) | 54 files (50 active, 4 commented-out), 384 declared actions + 40 inherited action names |
| Razor/Blazor UI | 116 routed pages, 129 components, 10 layouts/layout-chrome files, 5 app shells |
| Navigation | 23 menus, 100 items (Admin sidebar + submenus, Business/Public/Shared menus) |
| Data model | 40 core entities, 611 columns, relations parsed from EF snapshots; 136 tables total in snapshots |
| Design | 68 palette entries + typography, UI library, logos/assets, layout notes |

## 1. Projects / runtime topology

All projects are `net10.0` except legacy `DatabaseSeed` (`net5.0`, not in any solution). `Au.Net.*` packages are pinned to `1.1.44`; `UseLocalAuNet=true` switches to sibling `..\..\Au.Net` project references (`Directory.Build.targets`).

| Runtime | Project | Tech / port | Purpose |
|---|---|---|---|
| Public | `Public.Server/Au.ActiJobs.Public.Server.csproj` | ASP.NET Core Web + Blazor WASM host, HTTPS `0.0.0.0:5001`, dev host `dev.actijobs.com` | Public job-seeker API + WASM host |
| Business | `Business.Server/Au.ActiJobs.Business.Server.csproj` | ASP.NET Core Web + static SSR/InteractiveWebAssembly islands, `0.0.0.0:5002`, `dev.business.actijobs.com` | Business portal API + host |
| Admin | `Admin.Server/Au.ActiJobs.Admin.Server.csproj` | ASP.NET Core Web + Blazor WASM host, `0.0.0.0:5003`, `dev.admin.actijobs.com` | Admin API + host |
| StaticContent | `StaticContent/Au.ActiJobs.StaticContent.csproj` | ASP.NET Core static file host, `0.0.0.0:5004`, `dev.static.actijobs.com` | Serves configured static/CDN root |
| Orchestrator | `AppHost/Au.ActiJobs.AppHost.csproj` | Aspire AppHost SDK `13.0.0` | Local orchestration + docker-compose publish |

Key libraries/clients (33 projects total in JSON): `Admin.Client`, `Business.Client`, `Public.Client` (Blazor WebAssembly), `Blazor/Au.ActiJobs.Blazor.csproj` (shared Razor components/SVGs/menus), `Database` (`ActiJobsDbContext` + migrations), `Admin.Database` (`ActiAdminDbContext`), `Services` (shared domain services), `Shared` (DTOs/enums/BLL/permissions), `Resources` + `Admin.Resources` (JSON localization wrappers, `ComponentsRoutes`, `RoutesResources`, `BreadcrumResources`), `Shared.Controllers` (ListItem/Settings/GeoSearchCz), `Abstracts`/`Admin.Abstracts`/`Business.Abstracts` (API interfaces), Http/Mapping projects, `MongoDB`, `Tests` (xUnit + Testcontainers), `DatabaseSeed` (legacy, unused), `Shared/DTO` (not in solutions).

Data stores/integrations from docs/code: PostgreSQL 17 (Npgsql EF Core 10, extensions `citext`, `ltree`, `unaccent`), MongoDB attachments, Redis identity/cache, GoPay, Fio, ARES/Company Registry, Postmark/SMTP, Infisical, Seq/OpenTelemetry. No secret values were read or copied.

## 2. Server routes / controllers

Parsed from `*/Controllers/**/*Controller*.cs`. Routes normalized to concrete paths using route templates, cs-cz `RoutesResources.json` slugs where relevant, and stripping the `Async` suffix on `[action]` (matches `swagger.json`/`openapi.json`). Class-level `auth` is the default; action `auth` appears only when it overrides/adds to it.

| Project | Controller files (active) | Declared actions | Inherited names | Notes |
|---|---|---|---|---|
| `Public.Server` | 12 (11 active) | 80 | 13 (`IdentityControllerBase`: Login, Logout, RequestUserRegistration, ConfirmUserRegistration, GetClaims, AfterLogin, RequestPasswordReset, ConfirmPasswordReset, VerifyPasswordResetToken, RequestEmailChange, ConfirmEmailChange, ChangePassword, IsChangePasswordTimeLimitExceeded) | `UserController.cs` commented out. `OfferController` class roles `CompanyUser` (commented policy `HasValidMembership`). `AttachmentController` route `/attachments/{attachmentDownloadLinkId}/{mongoId}`. `SocketMonitoringController` 12 convention actions. |
| `Business.Server` | 21 (20 active) | 130 | 12 (Identity base, minus overridden actions) | `UserController.cs` commented out. `BusinessIdentityController` overrides `RequestUserRegistrationAsync`, adds `VerifySubaccountRegistrationAsync`, `ConfirmSubaccountRegistrationAsync`, `ForceClaimRefreshAsync`. `SocketMonitoringController` 12 convention actions. |
| `Admin.Server` | 18 (16 active) | 135 | 15 (`AdminIdentityController` 13 + `ToggleableAPIManagerController` get/set toggle state) | `AccountsController.cs` and `SocketMonitoringController.cs` fully commented out. Admin controllers are `[Authorize]` (authenticated). Largest: `CompanyController` 26, `PriceController` 22, `OfferController`/`ProfessionController`/`SettingController` 16 each. |
| `Shared.Controllers` | 3 (3 active) | 39 | 0 | `ListItemController` 32, `GeoSearchCzController` 4, `SettingsController` 3. |

Validation: every concrete parsed path exists in the corresponding generated `swagger.json` / `openapi.json`, except the 24 `/SocketMonitoring/*` convention actions (`[ApiExplorerSettings(IgnoreApi = true)]`; 12 in Public, 12 in Business).

Examples (full list in JSON `controllers[].actions[]` with `name`, `http`, `path`, `returns`, `params`, optional `auth`/`consumes`):
- `GET /api/Advertisement/GetAdvertisementDetail` → `DataResult<RecruitmentDetailDTO>`; `POST /api/Advertisement/SearchJob` (`AdvertisementSearchJobInputModel`); `POST /api/Advertisement/ReportAdvertisement`.
- `POST /api/Answer/SaveAnswerAnonymous` → `DataResult<AnswerKeysDTO>`; `POST /api/Offer/SaveDraftAdvertisement`, `SaveActiveOrSuspended`, `SaveInactive` (all `OfferInputModel`, multipart upload endpoints marked `consumes: multipart/form-data`).
- Admin: `POST /api/Offer/Advertise`, `Suspend`, `Unsuspend`, `SaveDraft`, `SaveActive`, `SaveInactive`; `POST /api/Ticket/Assign`, `SetProcessing`, `SetApproved`, `SetRefused`; `POST /api/Setting/UpdateCurrency`, `AddBank`, `UpdateBank`, `DeleteBank`; `GET /api/Order/...`, `GET /api/Fio/...`.
- Auth attributes: `roles=CompanyUser`, `roles=CompanyAdmin`, `roles=CompanyUser + roles=CompanyAdmin`, `policy=CanSpendActibons`, `policy=CanViewOrdersHistory`, combos such as `roles=CompanyAdmin + policy=CanAddSubaccounts` in JSON (normalized `nameof(...)` to short names).

## 3. Razor / Blazor UI

- **Routed pages:** 116 total — Admin.Client 54, Business.Client 41, Public.Client 21. Each entry in `ui.razor_pages` has `project`, `path`, `route` (+ `routes` when multiple, e.g. Business pages also expose `/cs-cz/...`), `title`, `headings[]`, `actions[]`, `labels[]`, `components[]`, optional `authorize`, `inherits`, `rendermodes`, `layout`. All routes resolved (0 unresolved).
- **Components:** 129 — Admin.Client 44, Au.ActiJobs.Blazor 48, Business.Client 31, Public.Client 5, Admin.Server 1 (`Pages/Error.cshtml`). Embedded views without routes (e.g. `Business.Client/Pages/Home/Home.razor`, `Home/Dashboard.razor`) are listed under components.
- **Layouts / chrome (10):** `Admin.Client/Layouts/MainLayout.razor` (fixed left `AuSideMenuRefactored`, mobile `AuSideMenu` in overlay, top bar `h-16`, `container py-10`, logout "Odhlásit se"), `NotLoggedInLayout.razor`; `Blazor/Components/Layout/AuFooter.razor` (links Pro firmy / Přihlášení / Registrace / Podmínky úživání / Obchodní podmínky / Vložit nabídku / Kontakt, © 2022 ActiUnit s.r.o.; not referenced by current layouts) and `AuForbidden.razor`; Business `AjMainLayout`, `AjHeader`, `AjBusinessMenu`; Public `AjMainLayout`, `AjHeader`, `AjEmailLayout`.
- **App shells (5):** `Admin.Client/App.razor`, `Business.Client/App.razor`, `Business.Client/Components/Routes.razor`, `Business.Server/Components/App.razor`, `Public.Client/App.razor`. They use `LocalizedRouter`/`AuthorizeRouteView` with default layout; Business.Server `App.razor` maps Razor components with InteractiveServer + InteractiveWebAssembly render modes registered, while `docs/TESTING.md` notes alpha Business pages use static SSR + WASM islands only (no auto/server islands).
- **Navigation menus (`ui.navigation`):** Admin `CreateSideMenu` 8 items: Tikety `/tikety`, Firmy `/firmy`, Inzerce `/inzerce`, Promo kódy `/promo`, Editace položek `/editace-polozek`, Platby `/platby`, Nastavení `/nastaveni`, Uživatelé `/uzivatele`. Admin submenus: EditingItems (6), Membership/Advertising/Actibons/Pricelists (5), ProfessionsAndCategories (3), CompanySettings (3), Settings (5: Lokalizace, Státy, Uživatelé ActiAdmina, Hostované služby (CRON), Banky), Accounts (2), MyAccount (2). Business menus: `CreateCompanyAdminAccountMenu` (8), `CreateCompanyUserAccountMenu` (5), `CreateUserAccountMenu` (4), `CreateSettingsMenu` (3), `CreateUnauthorizedUserSideMenu` (3), `CreateAuthorizedUserSideMenu` (5), `CreateAuthorizedUserQuickMenu` (2). Public menus (4; 15 items). Shared `Blazor/Utility/MenuHelper.cs` (4 menus) duplicates Business menus with minor wording differences. Each item has label, route (cs-cz, with `{Param}` placeholders where applicable), optional description/icon/disabled condition.
- **Top Au.Net.UI components by usage (not stripped comments):** `AuButton` 318, `AuDescriptionListItem` 219, `AuPaneContent` 187, `AuRender` 180, `AuIcon` 140, `AuNavLink` 122, `AuPaneDivider` 115, `AuInputText` 114, `AuPane` 110, `AuBreadcrumbs` 110, `AuPaneHeader` 77, `AuValidationErrorSummary` 70. Full top-60 counts in `ui.component_usage_counts`.
- **Czech routes to follow (examples):** Public `/` (home), `/hledani`, `/nabidka/{AdvertisementId:long}`, `/prihlaseni`, `/registrace`, `/ucet`, `/ucet/agenti`, `/ucet/nastaveni/zmena-hesla`; Business `/` (Home/registration steps), `/registrace`, `/prihlaseni`, `/ucet`, `/ucet/objednavka-sluzeb`, `/ucet/objednavky`, `/ucet/objednavky/detail/{OrderId:long}`, `/ucet/penezenka`, `/ucet/penezenka/objednavka`, `/ucet/penezenka/transakce`, `/ucet/uzivatele`, `/ucet/uzivatele/pridani`, `/ucet/firmy-udaje`, `/ucet/nastaveni`, `/nabidky/{PreselectedOfferState:int?}`, `/nabidky/vlozit/{OfferId:long?}`, `/nabidky/aktualizace/{OfferId:long}`, `/nabidky/inzerovat/{OfferId:long}`, `/odpovedi/{OfferId:long?}/{AdvertisementId:long?}`, `/profily-zamestnavatele`; Admin `/prihlaseni`, `/dashboard`, `/tikety`, `/firmy`, `/firmy/detail/{UserId}`, `/firmy/detail/{AccountId:int}/clenstvi`, `/firmy/detail/{AccountId:int}/objednavky-a-faktury`, `/firmy/detail/{AccountId:int}/nabidky/{PreselectedOfferState:int?}`, `/inzerce`, `/promo`, `/promo/vytvorit/{Id:long?}`, `/platby`, `/uzivatele`, `/ucty`, `/nastaveni`, `/nastaveni/staty/{SupportedCountryId:int?}`, `/nastaveni/banky`, `/editace-polozek`, `/editace-polozek/profese-kategorie`, `/editace-polozek/clenstvi-inzerce-actibony-ceniky`.

## 4. Visual scaffolding

- **UI library:** `Au.Net.UI.Blazor 1.1.44` (namespaces `Au.Net.UI.Blazor`, `Au.Net.UI.Theme`, `Au.Net.Blazor*`); layout primitives `AuHeader`, `AuCollapsibleSideMenu`, `AuSideMenuRefactored`, `AuSideMenu`, `AuOverlay`, `AuPane`/`AuPaneHeader`/`AuPaneContent`/`AuPaneFooter`, `AuFullPaneBackground`, `AuPage`, `AuModal`/`AuModalRefactored`, `Au5to7Layout`, `AuBreadcrumbs`, `AuEditForm`/`AuEditFormRefactored`, `AuAuthenticationAwarePage`.
- **CSS stack:** Tailwind CSS `^4.1.6` (`package.json`); active theme is `globals.css` (`@import "tailwindcss"` + `@theme`) compiled in Debug post-build to `app.min.css` (`tailwindcss -i ./wwwroot/css/globals.css -o ./wwwroot/css/app.min.css`). Legacy Tailwind v3 `tailwind.config.js` + `tailwind.css`/`tailwind.input.css` remain.
- **Legacy v3 hex palette** (identical in root and all three `*.Server/Properties/tailwind.config.js`; source group `legacy_tailwind_v3`):
  - `primary`: 900 `#1A9A9B`, 800 `#24B1B2`, 700 `#88CCCC`, 600 `#C4E6E6`, 500 `#DDF2F2`, 400 `#F2F9F9`
  - `secondary`: 900 `#343434`, 800 `#707070`, 700 `#B4B4B4`, 600 `#DDDDDD`, 500 `#EEEEEE`, 400 `#F7F7F7`
  - `danger`: 900 `#D55050`, 800 `#E17373`, 700 `#EC9D9D`, 600 `#F5BCBC`, 500 `#F9D2D2`, 400 `#FBE8E8`
  - `complementary`: 900 `#9B1A63`, 800 `#B22479`; `terciary`: `#FFFFFF`
- **Tailwind 4 active `@theme` (Admin + Public `globals.css`, identical; group `tailwind4_admin_public`):** `--color-au-primary-600: oklch(0.5404 0.092 195.74)` (500 `oklch(0.624 0.102 195.71)`, 700 `oklch(0.4303 0.073 196.07)`, full 950…50 scale in JSON); `--color-au-complementary-600: oklch(0.46 0.174 352.18)`, 500 `oklch(0.52 0.192 349.57)`, 400 `oklch(0.59 0.1317 345.22)`; families aliased to Tailwind tokens: secondary/neutral → `--color-neutral-*`, success → green, warning → orange, danger → red, info → sky; black `#000000`, white `#FFFFFF`.
- **Business Tailwind 4 base tokens (`Business.Server/wwwroot/css/globals.css`, group `tailwind4_business`):** `--color-au-primary: oklch(0.5404 0.092 195.74)`, `--color-au-secondary: var(--color-neutral-600)`, `--color-au-complementary: oklch(0.46 0.174 352.18)`, `--color-au-neutral: var(--color-neutral-600)`, `--color-au-success: var(--color-green-600)`, `--color-au-warning: var(--color-orange-600)`, `--color-au-danger: var(--color-red-600)`, `--color-au-info: var(--color-sky-600)`; all `au-*-950…50` shades are generated with `color-mix(in srgb, base 20%…80% black / 80%…5% white)`.
- **Typography:** `'Open Sans', sans-serif`; `@font-face` maps 400 → `OpenSans-Regular.ttf`, 500 → `OpenSans-Semibold.ttf`, 600 → `OpenSans-Bold.ttf` (`*/wwwroot/font/`; `Public.Client/wwwroot/fonts/`); `html { @apply text-au-secondary-600; font-family: 'Open Sans', sans-serif; }`. Legacy compiled `Admin.Server/wwwroot/css/tailwind.css` still has Tailwind v3 preflight; `Admin.Client/wwwroot/index.html` inline wordmark uses `font-family:'Prototype'`.
- **Logos/assets (actual values, group `brand_asset_hex`):** `AjLogoSvg.razor` (Public) fills `#343434`, `#1a9a9b`, `#ddd`, `#099`; `AjLogoBusinessSvg.razor` (Business) fills `#922176`, `#1a9a9b`, `#ddd`, `#099`; legacy `ActiJobs-logo.svg` uses `rgb(52,52,52)` / `rgb(26,154,155)`; `Admin MainLayout` header logo is `/svg/img/logo.svg` (legacy blue `#22528E`, plus `logo-actiunit.svg`); `pikto.svg` uses `#ECEEEF`/`#FFF`; favicons under `*/wwwroot/favico/` with `site.webmanifest` theme/background `#ffffff`; app title `"ActiJobs"`.
- **Layout notes:** Admin MainLayout left sidebar `max-w-xs`, content `lg:pl-80`, fixed white top bar `h-16`, user initials bubble/name, logout `Odhlásit se`; NotLoggedInLayout has no header/footer and `bg-au-secondary-200`. Business/Public `AjMainLayout` inherits `AuMainLayout`, `AjHeader` renders `AuHeader` + `AuCollapsibleSideMenu Position=Right`; Business logged-in trigger shows company name + menu/profile icons, logout posts `/api/BusinessIdentity/Logout`; Public header active buttons are "Přihlášení", "Pro firmy", menu icon (account/language modal markup is commented out). Static prototype `docs/prototypes/nakup-sluzeb/` exists for Nákup služeb (27 states per its README).

## 5. Data model (core 40 entities)

Parsed from `Database/Migrations/ActiJobsDbContextModelSnapshot.cs`, `Admin.Database/Migrations/ActiAdminContextModelSnapshot.cs`, DbSet declarations and `Database/Models`/`Admin.Database/Models` sources. Column convention: `nullable:true`/`key:true` emitted only when true; `db_type` only when different from CLR default; owned complex columns included on parent with `owned:true` and inferred prefix (shadow owned keys skipped).

| Entity (source) | Table | DbSet | Cols | Key relations / notes |
|---|---|---|---|---|
| `BusinessAccount` (`Database/Models/BusinessAccount.cs`) | `BusinessAccounts` | `BusinessAccounts` | 37 | SupportedCountry (FK, Cascade); owns BillingInformation → Address; ActibonsSummary JSON; Version xid |
| `BusinessCompany` | `BusinessCompanies` | `BusinessCompanies` | 15 | BusinessAccount (Cascade, inverse Companies); billing flag, verification state |
| `BusinessProfile` | `BusinessProfiles` | `BusinessProfiles` | 11 | BusinessAccount, BusinessCompany, EmployeeScope |
| `BusinessAccountMembership` | `BusinessAccountMemberships` | `BusinessAccountMemberships` | 19 | BusinessAccount, Membership (SetNull), Order (SetNull), FreeAdvertType (SetNull) |
| `BusinessAccountBankAccount` | `BusinessAccountBankAccounts` | `BusinessAccountBankAccounts` | 6 | BusinessAccount (Cascade, inverse BankAccounts) |
| `ActijobsBusinessUser` | `ActijobsBusinessUser` | `BusinessUsers` | 27 | BusinessAccount (optional FK); permissions jsonb; RegistrationStep; IsAdmin; identity timestamps |
| `ActijobsPublicUser` | `ActijobsPublicUser` | `PublicUsers` | 21 | Public identity user; no relations in snapshot |
| `Membership` | `Memberships` | `Memberships` | 12 | FreeAdvertType; membership parameters (limits, discount, flags) |
| `MembershipPrice` | `MembershipPrices` | `MembershipPrices` | 9 | Membership, SupportedCountry |
| `Actibon` | `Actibons` | `Actibons` | 6 | SupportedCountry, FreeMembership |
| `AdvertType` | `AdvertTypes` | `AdvertTypes` | 7 | No FK; display/auto-update/hot-tip fields |
| `AdvertTypePrice` | `AdvertTypePrices` | `AdvertTypePrices` | 4 | AdvertType, SupportedCountry; ABCost |
| `Offer` | `Offers` | `Offers` | 34 | Profile, Country, Education, WorkExperience, AccommodationOptions, SalaryCurrency, BusinessUser + collections |
| `Advertisement` | `Advertisements` | `Advertisements` | 47 | Offer, AdvertType, Profile, Country, Education, WorkExperience, AccommodationOptions, SalaryCurrency, BusinessUser; contact snapshot fields |
| `Answer` | `Answers` | `Answers` | 10 | Advertisement (Cascade, inverse Answers), ActijobsBusinessUser `ApplicationUser` (`ApplicationUserId`, nullable — see identity split note) |
| `AnswerAttachment` | `AnswerAttachments` | `AnswerAttachments` | 6 | Answer (Cascade); MongoId |
| `AnswerNote` | `AnswerNotes` | `AnswerNotes` | 3 | Answer (Cascade) |
| `Agent` | `Agents` | `Agents` | 5 | ActijobsBusinessUser `User` (Cascade), Education; notifications/description only |
| `Order` | `Orders` | `Orders` | 74 | Account, Membership, FreeAdvertType, OrderPromoCodeContent, PromoCode (SetNull); owns BillingInformation → Address; six `jsonb` StructuredPrice fields |
| `OrderDocument` | `OrderDocuments` | `OrderDocuments` | 46 | Order (Cascade, inverse OrderDocuments); billing owned; prices jsonb; PDF bytea |
| `OrderPromoCodeContent` | `OrderPromoCodeContent` | — (no explicit DbSet) | 7 | Membership; snapshot of applied promo content |
| `Transaction` | `Transactions` | `Transactions` | 9 | BusinessAccount (Cascade), Order, AdvertType; Direction/Type/AmountAB |
| `PromoCode` | `PromoCodes` | `PromoCodes` | 20 | SupportedCountry, Membership; citext unique Name; Version xid; usage limits/content fields |
| `PromoCodeUsage` | `PromoCodesUsage` | `PromoCodesUsage` | 5 | PromoCode (Cascade), BusinessAccount (SetNull) |
| `ActiJobsTicket` | `Tickets` | `Tickets` | 19 | Advertisement (SetNull), BusinessAccount as `Company` via `CompanyId` (SetNull); also AccountId, AdditionalInfo jsonb, Version xid, type/state ints |
| `ActiJobsTicketResponseTemplate` | `TicketResponseTemplates` | `TicketResponseTemplates` | 6 | Au.Net Ticketing base template |
| `Bank` | `Banks` | `Banks` | 5 | CountryCode, Name, BankCode, Swift |
| `SupportedCountry` | `SupportedCountries` | `SupportedCountries` | 41 | Country (Cascade), DefaultCurrency (Cascade), DefaultCulture, FioAccount; owns Supplier/BillingInformation/Address + VATRates |
| `Country` | `Countries` | `Countries` | 6 | List item (Value, OrderPosition, Published, SearchVector) |
| `Culture` | `Cultures` | `Cultures` | 6 | OriginalCulture; ISO, Name, OrderPosition, IsPublished |
| `Currency` | `Currencies` | `Currencies` | 6 | List item + CurrencyCode |
| `ExchangeRate` | `ExchangeRates` | `ExchangeRates` | 5 | SourceCurrency, DestinationCurrency; CentralExchangeRate |
| `PaymentMethod` | `PaymentMethods` | `PaymentMethods` | 12 | List item + CurrencyCode, PaymentInstrument, ImgUrl, SWIFT, IsInstant/IsEnabled/IsDeleted |
| `Affiliate` | `Affiliates` | `Affiliates` | 6 | Parent/child BusinessAccount FKs; settlement and Actibon amounts |
| `ActiJobsQueuedEmail` | `EmailQueue` | `EmailQueue` | 13 | Attachments FK; recipients array; dispatch timestamps |
| `EmailSentInstantly` | `EmailsSentInstantly` | `EmailsSentInstantly` | 6 | Subject, Body, Sender, Recipient, Date |
| `UserAgreement` | `UserAgreements` | `UserAgreements` | 4 | ActijobsBusinessUser (Cascade), Date, Description |
| `ProfessionNew` | `ProfessionsNew` | `ProfessionsNew` | 7 | Published/IsCategory/IsTopLevelCategory/IsLocked, SearchVector (translations/aliases/hierarchy live in separate tables) |
| `ActiAdminUser` (`Admin.Database/Models/Identity/ActiAdminUser.cs`) | `Users` | inherited identity context (no explicit DbSet) | 22 | Permissions jsonb; admin identity user |
| `ActiAdminUserLog` | `UserLogs` | `UserLogs` | 7 | SourceUser and TargetUser → ActiAdminUser; before/after json, Event, DateTime |

- **DbContexts:** `ActiJobsDbContext` (`Database/Context/ActiJobsDbContext.cs`, 128 snapshot entities / 128 tables / 123 active `DbSet` properties; PostgreSQL + citext/ltree/unaccent; latest migration `20261217120000_RenameProfessionAutoPublishToIsLocked`); `ActiAdminDbContext` (`Admin.Database/ActiAdminDbContext.cs`, 9 entities/9 tables, 2 declared `DbSet`s UserLogs + DataProtectionKeys plus inherited identity DbSets); `GeocoderCzDbContext` registered but entities not parsed.
- **Other snapshot tables (not expanded as entity objects):** 136 table names in `data_model.other_tables_in_snapshots` — includes translation tables (`CountriesTranslations`, `CurrenciesTranslations`, …), offer/advertisement relation tables (`OfferProfessions`, `AdvertisementBenefits`, `OfferSearchLocations`, …), identity role/claim/login/token tables, `ProfessionNew*` hierarchy tables, `ToggleableAPI*`, `FioAccounts`/`FioTransactions`, `CompanyRegistryCache`, `InvoiceDbFile`, `AnswerAttachmentDbFile`, etc.

## 6. Contradictions / unknowns vs BookStack domain (all 16 in `open_questions`)

1. **Admin navigation vs BookStack:** code sidebar = Tikety, Firmy, Inzerce, Promo kódy, Editace položek, Platby, Nastavení, Uživatelé (all `AuIcons.Gear`); BookStack also describes Homepage/dashboard, Uchazeči, Účetnictví, Zprávy, Služby, and a final left-menu page. `/dashboard` and `/ucty` exist but are not in the sidebar; `Firmy` corresponds to BookStack "Inzerenti".
2. **Admin placeholders:** `Advertisements.razor` only renders heading "Přehled inzercí"; `Users.razor` only "Přehled uživatelů"; no Admin pages/controllers for BookStack "Zprávy" (email queue/editor) or candidate ("Uchazeči") detail. Login currently lands on `/ucty`, not `/dashboard`.
3. **Missing entities/screens:** no entity/table/page/controller for BookStack "Smluvní dokumenty" (contract documents, versions, localizations). Public "Zprávy", e-mailing settings, device management and candidate profile have no pages/entities.
4. **Ticket types:** BookStack lists 9 ticket types; `Shared/Enums/Ticketing/ActiJobsTicketType.cs` has 6 (`CompanyAlreadyRegistered`, `VerifyCompanyIdentity`, `RenewAdvertising`, `ReportAdvertising`, `CommercialNameApproval`, `LogoApproval`); no explicit billing-info approval, listing unblock or "quick check" enum values; dedicated ticket UI components exist only for four types.
5. **Candidate identity split:** public auth uses `ActijobsPublicUser`, but `Answer.ApplicationUserId`, `Agent.UserId` and `UserSavedOffer.UserId` FK to `ActijobsBusinessUser` — confirm whether public candidates are stored as business users for portal data or schema is legacy/wrong.
6. **ActiAgent scope:** `Agent` has only Description, NotificationType, Education, EmploymentTypes, SuitabilityFor; fields/professions are commented out and no location/salary/frequency columns — BookStack describes full saved-search filters/history.
7. **Missing/planned screens:** Public "Předstránka" (pre-launch countdown) and "Výpis inzerentů (upgrade)" not found in pages/components/routes; only `docs/prototypes/nakup-sluzeb/` prototype exists (untracked working-tree dir).
8. **Promo codes/menu/routes:** BookStack naming format and active/ended grouping not encoded in `PromoCode`; some menu builder links are placeholders or duplicated (Public "Hlavní stránka" → `/ucet/ulozene-nabidky`, Business "Ceníky" → `/`); shared `Blazor/Utility/MenuHelper.cs` duplicates Business/Public builders with wording drift. Admin settings pages for `_SETTINGS_LOCALIZATION` and `_SETTINGS_HOSTEDSERVICES` exist as routes in `ComponentsRoutes.cs` but have no matching Razor page.

## 7. Extraction notes and limits

- Read-only: no `dotnet build/restore/run`, no writes to `D:\dev\ActiJobs`, no appsettings/`.env` values read or emitted.
- Routed pages/controllers are verified against source attributes; controller paths were cross-checked against generated `Public.Server/swagger.json`, `Business.Server/openapi.json`, `Admin.Server/swagger.json` (0 mismatches besides `ApiExplorerSettings(IgnoreApi = true)` SocketMonitoring actions).
- Inherited Au.Net base-controller actions are listed by name only (`inherited_actions`, from swagger/openapi); their signatures/auth live in Au.Net base classes.
- Razor `headings`/`actions`/`labels` are heuristically extracted from markup (including RenderFragments inside `@code`), dynamic `@` expressions excluded; `title` is the first static heading and may be a section heading where no static h1 exists. Comments (`@* *@`, `<!-- -->`, `//`) are stripped.
- Only cs-cz route slugs are used (other cultures in `RoutesResources.json`). Owned complex column DB names use EF Core owned-type prefix convention (`BillingInformation_Address_*`), not explicitly named in snapshot.
- Open questions are based on repo source + BookStack index titles (`bookstack-index.json`); full BookStack page bodies were not used for this snapshot and index text alone is noted where relevant.
