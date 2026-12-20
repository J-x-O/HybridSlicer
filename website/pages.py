"""The pages of the HybridSlicer website, each in English and German.

Every builder takes a Ctx (c.t(en, de) picks the language, c.url() keeps links in
it) and returns (title, description, body_html, options)."""
import html
import json

from build import REPO, icon

COFFEE = "https://buymeacoffee.com/jorgenvikinggod"


def faq(items):
    return '<div class="faq-list">' + "".join(
        f'<details class="faq-item"><summary>{q}</summary><div class="faq-body"><p>{a}</p></div></details>' for q, a in items
    ) + "</div>"


def section_head(eyebrow, title, text="", tag="h2", cls="eyebrow"):
    p = f"<p>{text}</p>" if text else ""
    return f'<div class="section-head"><span class="{cls}">{eyebrow}</span><{tag}>{title}</{tag}>{p}</div>'


# ================================================================ home
def home(c, image_map, version, downloads, readme, **_):
    t = c.t
    strings = {
        "slice": t("Slice plate", "Platte slicen"),
        "slicing": t("Slicing…", "Slicen…"),
        "reslice": t("Back to prepare", "Zurück zum Vorbereiten"),
        "ready": t("Ready · {n} objects on the plate", "Bereit · {n} Objekte auf der Platte"),
        "generating": t("Generating toolpaths…", "Werkzeugwege werden erzeugt…"),
        "complete": t("Preview · colour by height", "Vorschau · Farbe nach Höhe"),
        "layer": t("Layer", "Schicht"),
        "play": t("Play", "Abspielen"),
        "pause": t("Pause", "Pause"),
        "plateFilament": t("Filament · 0.20 mm layers", "Filament · 0,20 mm Schichten"),
        "plateResin": t("Resin · 0.05 mm layers", "Resin · 0,05 mm Schichten"),
    }
    # Each picture is made by docs/make-pictures.sh; keep the words to what the picture shows.
    shots = [
        ("fdm-prepare.png", t("Prepare", "Vorbereiten"),
         t("Choose the printer, filament and print quality on the left, then place, turn and size the models on the plate.", "Links Drucker, Filament und Druckqualität wählen, dann die Modelle auf der Platte platzieren, drehen und skalieren."),
         t("Prepare: printer, filament and settings beside the plate", "Vorbereiten: Drucker, Filament und Einstellungen neben der Platte")),
        ("fdm-preview.png", t("Preview", "Vorschau"),
         t("See every line type with its print time and share of the print, before anything reaches the printer.", "Jede Linienart mit ihrer Druckzeit und ihrem Anteil am Druck sehen, bevor etwas zum Drucker geht."),
         t("Preview: every line type with its time and share of the print", "Vorschau: jede Linienart mit Zeit und Anteil am Druck")),
        ("fdm-multi-tool.png", t("Several filaments", "Mehrere Filamente"),
         t("Load a filament in each tool, paint the model with them, and check every colour in the preview, prime tower included.", "Jedem Werkzeug ein Filament geben, das Modell damit bemalen und jede Farbe in der Vorschau prüfen, Reinigungsturm inklusive."),
         t("Several filaments: the bear painted in two colours on a four-tool printer, with its prime tower", "Mehrere Filamente: der Bär in zwei Farben bemalt, auf einem Drucker mit vier Werkzeugen, mit Reinigungsturm")),
        ("fdm-find.png", t("Find any setting", "Jede Einstellung finden"),
         t("Type a few letters in the search box and every matching setting shows up, whichever tab it is on.", "Ein paar Buchstaben ins Suchfeld tippen, und jede passende Einstellung erscheint, egal in welchem Reiter sie steht."),
         t("Search: “seam” finds every seam setting", "Suche: „naht“ findet jede Einstellung zur Naht")),
        ("fdm-plugins.png", t("Plugins", "Plugins"),
         t("Install plugins that change the print, then turn them on and set their values in the print settings.", "Plugins installieren, die den Druck ändern, und sie in den Druckeinstellungen einschalten und einstellen."),
         t("Plugins: the cards of two plugins in the print settings", "Plugins: die Karten zweier Plugins in den Druckeinstellungen")),
    ]
    tabs, imgs = "", ""
    for i, (f, title, desc, cap) in enumerate(shots):
        sel = i == 0
        w, h, url = image_map.get("shot:" + f) or image_map.get(f)
        tabs += f'''<button class="screen-tab" type="button" role="tab" id="screen-tab-{i}" aria-controls="screen-view" aria-selected="{'true' if sel else 'false'}" tabindex="{0 if sel else -1}" data-frame-title="HybridSlicer — {title}" data-caption="{t('Fig.', 'Abb.')} {i + 1:02d} — {cap}">
  <span class="screen-tab__index">{i + 1:02d}</span><span class="screen-tab__body"><span class="screen-tab__title">{title}</span><span class="screen-tab__desc">{desc}</span></span></button>'''
        lazy = "" if sel else 'loading="lazy" '
        imgs += f'<img class="screen-img{" is-active" if sel else ""}" src="{url}" width="{w}" height="{h}" alt="{t("Screenshot of HybridSlicer", "Bildschirmfoto von HybridSlicer")}: {cap}" {lazy}decoding="async">'

    def group(index, title, text, rows):
        r = "".join(f'<div class="spec-row"><h4>{a}</h4><p>{b}</p></div>' for a, b in rows)
        return f'<div class="feature-group"><div class="feature-group-label"><span class="group-index">{index}</span><h3>{title}</h3><p>{text}</p></div><div class="spec-rows">{r}</div></div>'

    groups = group(
        "01 / Filament", t("Every line under control", "Jede Linie im Griff"),
        t("Walls, infill, seams and supports — with the settings that make the difference between a good print and a great one.", "Wände, Füllung, Nähte und Stützen — mit den Einstellungen, die aus einem guten Druck einen sehr guten machen."),
        [
            (t("Z contouring", "Z-Konturierung"), t("Top surfaces and the walls under them follow the model's slope within a layer, smoothing the steps on domes and gentle slopes.", "Oberseiten und die Wände darunter folgen innerhalb einer Schicht der Neigung des Modells und glätten die Stufen auf Kuppeln und flachen Schrägen.")),
            (t("Seventeen infill patterns", "Siebzehn Füllmuster"), t("Gyroid, cubic, lightning-style, Hilbert curve and more — and other walls or infill between two heights.", "Gyroid, kubisch, Blitz-artig, Hilbert-Kurve und mehr — und andere Wände oder Füllung zwischen zwei Höhen.")),
            (t("Built-in calibration tests", "Eingebaute Kalibriertests"), t("Temperature tower, flow, max flow, speed ripple, retraction, pressure advance and first layer — made from the Calibrate menu.", "Temperaturturm, Fluss, maximaler Fluss, Speed Ripple, Rückzug, Pressure Advance und erste Schicht — direkt aus dem Menü Kalibrieren.")),
            (t("Mouse-ear brims &amp; scarf seams", "Mausohr-Ränder &amp; Schalnähte"), t("Brim pads at sharp corners hold the print to the bed; the outer wall fades in and out at the seam.", "Randpads an spitzen Ecken halten den Druck auf dem Bett; die Außenwand blendet an der Naht ein und aus.")),
            (t("Bring your presets", "Eigene Profile mitbringen"), t("Import OrcaSlicer and Bambu Studio presets. Settings without a match are listed, never dropped.", "OrcaSlicer- und Bambu-Studio-Profile importieren. Einstellungen ohne Gegenstück werden aufgelistet, nie verworfen.")),
        ],
    ) + group(
        t("02 / Colour", "02 / Farbe"), t("Several filaments, one print", "Mehrere Filamente, ein Druck"),
        t("Paint, mix and assign filaments and nozzles — the prime tower purges exactly what each change needs.", "Filamente und Düsen malen, mischen und zuweisen — der Reinigungsturm spült genau so viel, wie jeder Wechsel braucht."),
        [
            (t("Paint with filaments", "Mit Filamenten malen"), t("Brush, fill and erase tools colour the surface; each colour reaches a chosen depth into the part.", "Pinsel, Füllen und Radierer färben die Oberfläche; jede Farbe reicht bis in eine gewählte Tiefe.")),
            (t("Mixed filaments", "Gemischte Filamente"), t("Alternate filaments layer by layer so the eye blends them — red, yellow, yellow becomes orange.", "Filamente Schicht für Schicht abwechseln, sodass das Auge sie mischt — Rot, Gelb, Gelb wird Orange.")),
            (t("A filament for each feature", "Ein Filament je Bereich"), t("Different filament for walls, infill, top, bottom, support or support interface.", "Anderes Filament für Wände, Füllung, Ober- und Unterseite, Stützen oder Stützkontakt.")),
            (t("Several nozzle sizes", "Mehrere Düsengrößen"), t("A fine nozzle for the outer wall, a big one for the infill — detail and speed in one print.", "Eine feine Düse für die Außenwand, eine große für die Füllung — Details und Tempo in einem Druck.")),
        ],
    ) + group(
        "03 / Resin", t("Resin without guesswork", "Resin ohne Rätselraten"),
        t("Supports, hollowing and the checks that save a failed print — in the same program as your filament jobs.", "Stützen, Aushöhlen und die Prüfungen, die einen Fehldruck verhindern — im selben Programm wie Ihre Filament-Drucke."),
        [
            (t("Automatic supports", "Automatische Stützen"), t("Thin tips that snap off cleanly, branches, cross-bracing and a raft — plus hand-placed points.", "Dünne Spitzen, die sauber abbrechen, Äste, Querstreben und ein Floß — plus Punkte von Hand.")),
            (t("Hollowing &amp; drain holes", "Aushöhlen &amp; Ablauflöcher"), t("Chosen wall thickness, an optional inner lattice, and drain holes at the lowest point or by hand: round, oval or a funnel, as deep as you set them.", "Wählbare Wandstärke, optionales Innengitter und Ablauflöcher am tiefsten Punkt oder von Hand: rund, oval oder als Trichter, so tief wie eingestellt.")),
            (t("Checks before printing", "Prüfungen vor dem Druck"), t("Warnings for parts that start in mid-air and resin trapped inside, with time, volume and cost.", "Warnungen bei Teilen, die in der Luft beginnen, und eingeschlossenem Resin — mit Zeit, Volumen und Kosten.")),
            (t("Every common file", "Alle gängigen Dateien"), t("SL1, CTB, GOO, Anycubic, NanoDLP and LUMEN — or G-code for Marlin, Klipper and RepRapFirmware.", "SL1, CTB, GOO, Anycubic, NanoDLP und LUMEN — oder G-Code für Marlin, Klipper und RepRapFirmware.")),
        ],
    ) + group(
        "04 / Plugins", t("Add what you need", "Ergänzen, was Sie brauchen"),
        t("Plugins add features without a new version: one file each, in a sandbox, the same on every system.", "Plugins ergänzen Funktionen ohne neue Version: je eine Datei, in einer Sandbox, auf jedem System gleich."),
        [
            (t("Change the print", "Den Druck ändern"), t("Change the G-code, each layer's lines, or each resin layer's exposure and lift — with values saved in the print settings.", "G-Code, die Linien jeder Schicht oder Belichtung und Hub jeder Resin-Schicht ändern — mit Werten, die in den Druckeinstellungen gespeichert werden.")),
            (t("Models and file formats", "Modelle und Dateiformate"), t("Make models from a few values, change the selected model, or save in a file format of your own.", "Modelle aus wenigen Werten erzeugen, das gewählte Modell ändern oder in einem eigenen Dateiformat speichern.")),
            (t("Cards, menus and buttons", "Karten, Menüs und Knöpfe"), t("Plugins add cards, menu items and toolbar buttons; what they change, Undo takes back in one step.", "Plugins fügen Karten, Menüeinträge und Werkzeugknöpfe hinzu; was sie ändern, nimmt Rückgängig in einem Schritt zurück.")),
            (t("Safe by design", "Sicher gebaut"), t("No access to your files or the network. A plugin that wants more says so before it is installed.", "Kein Zugriff auf Ihre Dateien oder das Netz. Ein Plugin, das mehr möchte, sagt es vor der Installation.")),
            (t("Write your own — or let an agent", "Selbst schreiben — oder einen Agenten lassen"), t("A template, a Rust library and eight examples; AI agents check plugins and slice with them over MCP.", "Eine Vorlage, eine Rust-Bibliothek und acht Beispiele; KI-Agenten prüfen Plugins und slicen damit über MCP.")),
        ],
    )

    every = "".join(
        f'<details class="faq-item"><summary>{title}</summary><div class="faq-body readme-body">{body}</div></details>' for title, body in readme["features"]
    )

    def tile(system, name, ic):
        files = "".join(f'<a class="tile-file" href="{url}" data-asset="{html.escape(pattern)}">{label}</a>' for label, url, pattern in downloads[system])
        return f'<div class="platform-tile">{ic}<span><span class="tile-name">{name}</span><span class="tile-files">{files}</span></span></div>'

    def box(summary, text, code):
        return f'<details class="apt-box"><summary>{summary}</summary>{text}<pre>{html.escape(code)}</pre></details>'

    body = f"""
<header class="hero hero--plate">
  <div class="hero-copy"><div class="hero-copy__inner">
    <span class="eyebrow">{t("Open-source slicer · Filament &amp; resin", "Open-Source-Slicer · Filament &amp; Resin")}</span>
    <h1>{t("Every layer, every printer, one slicer.", "Jede Schicht, jeder Drucker, ein Slicer.")}</h1>
    <p class="hero-sub">{t("HybridSlicer is a free, open-source slicer for filament (FDM) and resin (MSLA) 3D printers. Calibration tests built in, a filament for every feature, and tuned profiles for filament and resin printers — on Linux, Windows and macOS.", "HybridSlicer ist ein freier Open-Source-Slicer für Filament- (FDM) und Resin-3D-Drucker (MSLA). Kalibriertests eingebaut, ein Filament für jeden Bereich und abgestimmte Profile für Filament- und Resin-Drucker — für Linux, Windows und macOS.")}</p>
  </div></div>
  <div class="hero-cta">
    <div class="hero-cta-group">
      <a class="btn btn-primary" href="{c.url('/#download')}">{t("Download HybridSlicer", "HybridSlicer herunterladen")}</a>
      <a class="btn btn-secondary" href="{c.url('/wiki/')}">{t("Read the manual", "Handbuch lesen")}</a>
    </div>
    <div class="hero-meta"><span>{t("Free &amp; open source", "Frei &amp; quelloffen")}</span><span>Linux / Windows / macOS</span><span>MIT / Apache-2.0</span></div>
  </div>
  <div class="plate-stage" data-plate data-bear="/assets/bear.bin">
    <p id="plate-desc" class="visually-hidden">{t("An interactive print plate: drag to turn it, press Slice plate, then move the layer slider.", "Eine interaktive Druckplatte: zum Drehen ziehen, Platte slicen drücken, dann den Schicht-Regler bewegen.")}</p>
    <canvas class="plate-canvas" role="img" aria-describedby="plate-desc" aria-label="{t("The print plate with starter bears", "Die Druckplatte mit Starter-Bären")}"></canvas>
    <div class="plate-label" data-plate-label>{strings["plateFilament"]}</div>
    <img class="plate-fallback" src="{image_map["shot:fdm-prepare.png"][2]}" width="{image_map["shot:fdm-prepare.png"][0]}" height="{image_map["shot:fdm-prepare.png"][1]}" alt="{t("The plate in HybridSlicer with the starter bear", "Die Platte in HybridSlicer mit dem Starter-Bären")}" loading="lazy" decoding="async">
  </div>
  <div class="plate-panel-cell">
    <div class="plate-panel" data-print="filament" role="group" aria-label="{t("Slicer controls", "Slicer-Bedienung")}">
      <div class="plate-panel__row">
        <span class="plate-panel__label" data-plate-status aria-live="polite">{strings["ready"].replace("{n}", "3")}</span>
        <div class="plate-panel__actions">
          <div class="mode-switch" role="group" aria-label="{t("Printer type", "Druckerart")}"><button type="button" data-mode="filament" aria-pressed="true">Filament</button><button type="button" data-mode="resin" aria-pressed="false">Resin</button></div>
          <button class="panel-btn" type="button" data-plate-arrange><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 3h8v8H3zM13 3h8v8h-8zM3 13h8v8H3zM13 13h8v8h-8z"/></svg>{t("Arrange", "Anordnen")}</button>
          <button class="slice-btn is-idle" type="button" data-plate-slice><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h10"/></svg><span data-plate-slice-label>{strings["slice"]}</span></button>
        </div>
      </div>
      <div class="plate-progress" data-plate-progress hidden><span class="plate-progress__track"><span class="plate-progress__fill"></span></span><span data-plate-progress-val>0%</span></div>
      <div class="plate-scrub" data-plate-scrub hidden>
        <input class="plate-range" type="range" min="0" max="23" value="23" step="1" aria-label="{t("Visible layers", "Sichtbare Schichten")}">
        <div class="plate-readout">
          <button class="panel-btn" type="button" data-plate-play><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4v16l13-8z"/></svg><span data-plate-play-label>{strings["play"]}</span></button>
          <span>{strings["layer"]} <b data-plate-layer>23 / 23</b></span><span>{t("height", "Höhe")} <b data-plate-z>0.00 mm</b></span>
          <span class="plate-legend">{t("low", "tief")}<span class="plate-legend__bar"></span>{t("high", "hoch")}</span>
        </div>
      </div>
    </div>
  </div>
  <script type="application/json" id="plate-strings">{json.dumps(strings, ensure_ascii=False)}</script>
</header>

<section class="screens-section" id="screens">
  <div class="container">
    {section_head(t("Inside the app", "In der App"), t("The real slicer, screen by screen", "Der echte Slicer, Bild für Bild"), t("Real screenshots from the HybridSlicer desktop app, not mockups. Pick a screen to see where you'll spend your time.", "Echte Bildschirmfotos aus der HybridSlicer-App, keine Entwürfe. Wählen Sie eine Ansicht, um zu sehen, wo Sie Ihre Zeit verbringen."), cls="eyebrow eyebrow--big")}
    <div class="screens" data-screens>
      <div class="screens-tabs" role="tablist" aria-label="{t("App screens", "App-Ansichten")}">{tabs}</div>
      <figure class="screen-figure">
        <div class="screen-frame">
          <div class="screen-frame__bar"><span data-screen-title>HybridSlicer — {shots[0][1]}</span><span class="screen-frame__count" data-screen-count>01 / 04</span></div>
          <div class="screen-frame__view" id="screen-view" role="tabpanel">{imgs}</div>
        </div>
        <figcaption class="screen-caption"><span data-screen-caption>{t('Fig.', 'Abb.')} 01 — {shots[0][3]}</span><span>Linux / Windows / macOS</span></figcaption>
      </figure>
    </div>
  </div>
</section>

<section class="section section--line" id="features">
  <div class="container">
    {section_head(t("Feature set", "Funktionen"), t("Built for filament and resin alike", "Gebaut für Filament und Resin"), t("HybridSlicer treats both kinds of printing as one craft: measure, adjust and check — down to every line, support and layer picture.", "HybridSlicer behandelt beide Druckarten als ein Handwerk: messen, anpassen und prüfen — bis zu jeder Linie, Stütze und jedem Schichtbild."), cls="eyebrow eyebrow--big")}
    {groups}
    <div class="every-feature">
      <h3>{t("Every feature", "Alle Funktionen")}</h3>
      <p>{t("The full list, as it stands in the", "Die vollständige Liste, wie sie in der")} <a class="text-link" href="{REPO}#features">README</a>{t(".", " steht (auf Englisch).")}</p>
      <div class="faq-list">{every}</div>
    </div>
  </div>
</section>

<section class="oss-band" id="open-source">
  <div class="container">
    <div class="oss-copy">
      <span class="eyebrow eyebrow--big">Open source</span>
      <h2>{t("Yours to inspect, build, and improve", "Zum Prüfen, Bauen und Verbessern")}</h2>
      <p>{t("HybridSlicer is dual-licensed under MIT or Apache-2.0 and developed in the open on GitHub. No account, no telemetry — at start it only asks GitHub once whether there is a newer version, and you can turn that off.", "HybridSlicer steht unter MIT- oder Apache-2.0-Lizenz und wird offen auf GitHub entwickelt. Kein Konto, keine Telemetrie — beim Start fragt es nur einmal bei GitHub nach einer neueren Version, und das lässt sich abschalten.")}</p>
      <div class="oss-cta">
        <a class="btn btn-primary" href="{REPO}">{icon("github")}{t("View on GitHub", "Auf GitHub ansehen")}</a>
        <a class="btn btn-secondary" href="{COFFEE}">{t("Support the project", "Projekt unterstützen")}</a>
      </div>
    </div>
    <div class="oss-readout" role="group" aria-label="{t("Project facts", "Projektdaten")}">
      <div class="readout-row"><span class="readout-key">{t("License", "Lizenz")}</span><span class="readout-val">MIT / Apache-2.0</span></div>
      <div class="readout-row"><span class="readout-key">{t("Platforms", "Plattformen")}</span><span class="readout-val">Linux / Windows / macOS</span></div>
      <div class="readout-row"><span class="readout-key">{t("Latest release", "Neueste Version")}</span><span class="readout-val"><a href="{c.url('/changelog/')}" data-gh="version">v{version}</a></span></div>
      <div class="readout-row"><span class="readout-key">{t("GitHub stars", "GitHub-Sterne")}</span><span class="readout-val" data-gh="stars">—</span></div>
      <div class="readout-row"><span class="readout-key">{t("Source", "Quelle")}</span><span class="readout-val"><a href="{REPO}">Jorgen-VikingGod/HybridSlicer</a></span></div>
    </div>
  </div>
</section>

<section class="section section--line" id="download">
  <div class="container">
    {section_head("Downloads", t("Get HybridSlicer", "HybridSlicer holen"), t("Free for every platform. All builds are published on GitHub Releases and linked from this site only.", "Kostenlos für jede Plattform. Alle Versionen erscheinen auf GitHub Releases und werden nur von hier verlinkt."), cls="eyebrow eyebrow--big")}
    <p class="download-version">{t("Version", "Version")} <b>{version}</b> · <a class="text-link" href="{c.url('/changelog/')}">{t("What's new", "Was ist neu")}</a></p>
    <div class="platform-strip">
      {tile("windows", "Windows", icon("windows"))}
      {tile("macos", "macOS", icon("apple"))}
      {tile("linux", "Linux", icon("linux"))}
    </div>
    <p class="download-note">{t("Every file, checksums and signatures are on the", "Alle Dateien, Prüfsummen und Signaturen stehen auf der")} <a class="text-link" href="{REPO}/releases/latest">{t("Releases page", "Release-Seite")}</a>. {t("The Windows and macOS installers aren't code-signed yet, so the system warns on first start; on macOS, right-click the app and choose Open.", "Die Installer für Windows und macOS sind noch nicht signiert, daher warnt das System beim ersten Start; unter macOS die App mit Rechtsklick und Öffnen starten.")} {t("The program asks GitHub at start whether there is a newer version, and installs it when you agree.", "Das Programm fragt beim Start bei GitHub nach einer neueren Version und installiert sie, wenn Sie zustimmen.")}</p>
    {box(t("Debian and Ubuntu: install from the apt repository (with updates)", "Debian und Ubuntu: aus dem apt-Repository installieren (mit Updates)"), "", readme["apt"])}
    {box(t("Flatpak: install the downloaded file", "Flatpak: die geladene Datei installieren"), "", readme["flatpak"])}
    {box(t("Check a download", "Einen Download prüfen"), '<p class="apt-box__text">' + t("Each release has a <code>SHA256SUMS.txt</code>, signed with the project's release key. The key's fingerprint is", "Jede Version hat eine <code>SHA256SUMS.txt</code>, signiert mit dem Release-Schlüssel des Projekts. Sein Fingerabdruck ist") + f' <code>{readme["fingerprint"]}</code>.</p>', readme["verify"])}
  </div>
</section>

<section class="section section--line" id="faq">
  <div class="container">
    {section_head("FAQ", t("Frequently asked questions", "Häufige Fragen"), cls="eyebrow eyebrow--big")}
    {faq([
        (t("Is HybridSlicer free and open source?", "Ist HybridSlicer kostenlos und quelloffen?"), t("Yes. It is free to use and dual-licensed under MIT or Apache-2.0, at your option. The whole source code is on GitHub.", "Ja. Es ist kostenlos und steht nach Wahl unter MIT- oder Apache-2.0-Lizenz. Der gesamte Quellcode liegt auf GitHub.")),
        (t("Which printers does it work with?", "Mit welchen Druckern funktioniert es?"), t("Filament printers running Marlin, Klipper or RepRapFirmware, and resin printers that read SL1, CTB, GOO, Anycubic, NanoDLP or LUMEN files. It can send jobs to OctoPrint, Moonraker, PrusaLink and Duet.", "Filamentdrucker mit Marlin, Klipper oder RepRapFirmware und Resin-Drucker, die SL1-, CTB-, GOO-, Anycubic-, NanoDLP- oder LUMEN-Dateien lesen. Aufträge lassen sich an OctoPrint, Moonraker, PrusaLink und Duet senden.")),
        (t("Can I keep my OrcaSlicer or Bambu Studio presets?", "Kann ich meine OrcaSlicer- oder Bambu-Studio-Profile behalten?"), t("Yes. Import printer, filament and process presets as JSON files or export bundles. Settings that have no counterpart are listed in a report, never dropped silently.", "Ja. Drucker-, Filament- und Prozessprofile lassen sich als JSON-Dateien oder Export-Pakete importieren. Einstellungen ohne Gegenstück werden in einem Bericht aufgelistet, nie stillschweigend verworfen.")),
    ])}
  </div>
</section>

<section class="section section--line" id="partners">
  <div class="container">
    {section_head(t("For vendors", "Für Hersteller"), t("Partner with HybridSlicer", "Partner von HybridSlicer werden"), t("Printer makers and filament or resin vendors can get their machines and materials built in as ready-made presets. Free of charge, reviewed in the open on GitHub.", "Druckerhersteller und Anbieter von Filament oder Resin können ihre Geräte und Materialien als fertige Profile einbauen lassen. Kostenlos und offen auf GitHub geprüft."), cls="eyebrow eyebrow--big")}
    <a class="btn btn-primary" href="{c.url('/partner-program/')}">{t("Explore the Partner Program", "Zum Partnerprogramm")}</a>
  </div>
</section>
"""
    return (
        t("HybridSlicer — the slicer for filament and resin 3D printers", "HybridSlicer — der Slicer für Filament- und Resin-3D-Drucker"),
        t("Official HybridSlicer website. Download the free, open-source slicer for filament (FDM) and resin (MSLA) 3D printers for Linux, Windows and macOS.", "Offizielle HybridSlicer-Website. Den freien Open-Source-Slicer für Filament- (FDM) und Resin-3D-Drucker (MSLA) für Linux, Windows und macOS herunterladen."),
        body, {},
    )


# ================================================================ about
def about(c, **_):
    t = c.t
    body = f"""
<header class="page-hero">
  <div class="container hero-split">
    <div>
      <span class="eyebrow">{t("About the project", "Über das Projekt")}</span>
      <h1>{t("About HybridSlicer", "Über HybridSlicer")}</h1>
      <p class="page-sub">{t("HybridSlicer is a free, open-source <strong>3D printing slicer</strong> that prepares models for <strong>filament (FDM)</strong> and <strong>resin (MSLA)</strong> printers in one program. Written in Rust and drawn on the graphics card, it is built for speed, precision and honest checks. To learn every feature, read the", "HybridSlicer ist ein freier, quelloffener <strong>3D-Druck-Slicer</strong>, der Modelle für <strong>Filament- (FDM)</strong> und <strong>Resin-Drucker (MSLA)</strong> in einem Programm vorbereitet. In Rust geschrieben und auf der Grafikkarte gezeichnet, ist er auf Tempo, Genauigkeit und ehrliche Prüfungen ausgelegt. Alle Funktionen erklärt das")} <a class="text-link" href="{c.url('/wiki/')}">{t("manual", "Handbuch")}</a>.</p>
    </div>
    <div class="about-illustration" aria-hidden="true"><img src="/assets/icon-64.png" alt="" width="44" height="44"><span>Hybrid<br>Slicer</span></div>
  </div>
</header>

<section class="about-section">
  <div class="container">
    <div class="about-prose">
      <span class="eyebrow eyebrow--big">{t("The maker", "Der Macher")}</span>
      <h2>Jürgen Könnemann</h2>
      <p>{t("HybridSlicer is made by <strong>Jürgen Könnemann</strong> (Jorgen-VikingGod on GitHub) in his spare time. It brings filament and resin printing together in one fast, native program, so one workflow covers both kinds of printer.", "HybridSlicer wird von <strong>Jürgen Könnemann</strong> (Jorgen-VikingGod auf GitHub) in seiner Freizeit entwickelt. Es vereint Filament- und Resin-Druck in einem schnellen, nativen Programm, sodass ein Arbeitsablauf beide Druckerarten abdeckt.")}</p>
      <p>{t("It is built on <strong>craft-libs</strong>, the shared libraries of the ArtCraft community, so its window, menus and keys work like those of the other Craft apps — and fixes reach all of them.", "Es baut auf <strong>craft-libs</strong> auf, den gemeinsamen Bibliotheken der ArtCraft-Community. So funktionieren Fenster, Menüs und Tasten wie in den anderen Craft-Apps — und Verbesserungen erreichen alle.")}</p>
    </div>
    <div class="about-grid">
      <div class="about-card"><h3>{t("Mission", "Ziel")}</h3><p>{t("One reliable slicer for filament and resin that shows you what will happen before it happens — time, material, floating parts and trapped resin.", "Ein verlässlicher Slicer für Filament und Resin, der zeigt, was passieren wird, bevor es passiert — Zeit, Material, schwebende Teile und eingeschlossenes Resin.")}</p></div>
      <div class="about-card"><h3>{t("Values", "Werte")}</h3><p>{t("Open source, original work, no telemetry, and settings that are listed rather than silently dropped.", "Open Source, eigene Arbeit, keine Telemetrie und Einstellungen, die aufgelistet statt stillschweigend verworfen werden.")}</p></div>
      <div class="about-card"><h3>{t("Community", "Community")}</h3><p>{t("Report issues or ideas on", "Fehler oder Ideen auf")} <a href="{REPO}/issues">GitHub</a>{t(", improve the translations, or read the", " melden, die Übersetzungen verbessern oder das")} <a href="{c.url('/wiki/')}">{t("manual", "Handbuch")}</a>{t(".", " lesen.")}</p></div>
    </div>
  </div>
</section>

<section class="about-section section--line">
  <div class="container"><div class="about-prose">
    <span class="eyebrow eyebrow--orange eyebrow--big">{t("Verify your source", "Quelle prüfen")}</span>
    <h2>{t("Original and independent", "Eigenständig und unabhängig")}</h2>
    <p>{t("HybridSlicer is an independent project with its own code, names and artwork. The only official places are <strong>hybridslicer.de</strong> and the <strong>GitHub repository</strong>. Always download from the official", "HybridSlicer ist ein unabhängiges Projekt mit eigenem Code, eigenen Namen und eigener Gestaltung. Die einzigen offiziellen Adressen sind <strong>hybridslicer.de</strong> und das <strong>GitHub-Repository</strong>. Laden Sie immer von der offiziellen")} <a class="text-link" href="{REPO}/releases/latest">{t("Releases page", "Release-Seite")}</a>{t(".", " herunter.")}</p>
  </div></div>
</section>

<section class="about-section section--line">
  <div class="container">
    {section_head("FAQ", t("Frequently asked questions", "Häufige Fragen"), cls="eyebrow eyebrow--big")}
    {faq([
        (t("Is HybridSlicer free?", "Ist HybridSlicer kostenlos?"), t("Yes, completely. If it saves you a print or two, you can buy the maker a beer or a coffee.", "Ja, vollständig. Wenn es Ihnen ein, zwei Drucke rettet, können Sie dem Entwickler ein Bier oder einen Kaffee spendieren.")),
        (t("Is HybridSlicer open source?", "Ist HybridSlicer Open Source?"), t("Yes. The code is on GitHub under MIT or Apache-2.0, at your option.", "Ja. Der Code liegt auf GitHub, nach Wahl unter MIT oder Apache-2.0.")),
        (t("Where can I safely download HybridSlicer?", "Wo kann ich HybridSlicer sicher herunterladen?"), t("From the GitHub Releases page, linked from this site. Each release has signed SHA256 checksums.", "Von der GitHub-Release-Seite, die von hier verlinkt ist. Jede Version hat signierte SHA256-Prüfsummen.")),
        (t("Which platforms are supported?", "Welche Plattformen werden unterstützt?"), t("Installers are made for Linux (.deb, AppImage, Flatpak), Windows (.msi) and macOS (.dmg). So far Linux is the one that has been built and run the most.", "Installer gibt es für Linux (.deb, AppImage, Flatpak), Windows (.msi) und macOS (.dmg). Bisher ist Linux am meisten gebaut und genutzt.")),
    ])}
  </div>
</section>
"""
    return (t("About HybridSlicer — the project and its maker", "Über HybridSlicer — das Projekt und sein Macher"),
            t("What HybridSlicer is, who makes it and how it stays independent and open source.", "Was HybridSlicer ist, wer es macht und wie es unabhängig und quelloffen bleibt."), body, {})


# ================================================================ contact
def contact(c, **_):
    t = c.t

    def card(ic, title, text, label, href):
        return f'<div class="contact-card"><span class="card-icon">{icon(ic)}</span><h3>{title}</h3><p>{text}</p><a class="btn btn-secondary" href="{href}">{label}</a></div>'

    pp = c.url("/partner-program/")
    pv = c.url("/privacy/")
    rows = [
        (t("Security", "Sicherheit"), t(f'If you find a security problem, report it privately through a <a class="text-link" href="{REPO}/security/advisories/new">GitHub security advisory</a>. Please don\'t open a public issue for it.', f'Wenn Sie ein Sicherheitsproblem finden, melden Sie es vertraulich über eine <a class="text-link" href="{REPO}/security/advisories/new">GitHub-Sicherheitsmeldung</a>. Bitte kein öffentliches Issue dafür öffnen.')),
        (t("Translations", "Übersetzungen"), t("The app speaks English, German, French and Spanish. Better wording is welcome as a pull request to the translation table.", "Die App spricht Englisch, Deutsch, Französisch und Spanisch. Bessere Formulierungen sind als Pull Request zur Übersetzungstabelle willkommen.")),
        (t("Business &amp; partnerships", "Geschäftliches &amp; Partnerschaften"), t(f'Printer makers and filament or resin vendors can apply through the <a class="text-link" href="{pp}">Partner Program</a>.', f'Druckerhersteller und Anbieter von Filament oder Resin können sich über das <a class="text-link" href="{pp}">Partnerprogramm</a> bewerben.')),
        (t("Privacy", "Datenschutz"), t(f'What this site stores and sends is explained in the <a class="text-link" href="{pv}">privacy policy</a>.', f'Was diese Website speichert und sendet, steht in der <a class="text-link" href="{pv}">Datenschutzerklärung</a>.')),
        (t("Verify official channels", "Offizielle Kanäle prüfen"), t("The only official places are <strong>hybridslicer.de</strong> and <strong>github.com/Jorgen-VikingGod/HybridSlicer</strong>. Releases are signed; beware of copies elsewhere.", "Die einzigen offiziellen Adressen sind <strong>hybridslicer.de</strong> und <strong>github.com/Jorgen-VikingGod/HybridSlicer</strong>. Versionen sind signiert; Vorsicht vor Kopien anderswo.")),
    ]
    rows_html = "".join(f'<div class="contact-row"><h3>{a}</h3><p>{b}</p></div>' for a, b in rows)
    body = f"""
<header class="page-hero">
  <div class="container">
    <span class="eyebrow">{t("Contact", "Kontakt")}</span>
    <h1>{t("Contact HybridSlicer", "HybridSlicer kontaktieren")}</h1>
    <p class="page-sub">{t("Bug reports and feature requests belong on GitHub. For everything else — translations, vendors, security, privacy — find the right channel below, or see the", "Fehlermeldungen und Wünsche gehören auf GitHub. Für alles andere — Übersetzungen, Hersteller, Sicherheit, Datenschutz — finden Sie unten den richtigen Weg, oder sehen Sie ins")} <a class="text-link" href="{c.url('/impressum/')}">Impressum</a>.</p>
  </div>
</header>
<section class="section">
  <div class="container">
    {section_head(t("Development", "Entwicklung"), t("Bugs &amp; feature requests — on GitHub", "Fehler &amp; Wünsche — auf GitHub"), t("HybridSlicer is developed in the open. Please file bugs and ideas as GitHub issues so they can be tracked and found by other users.", "HybridSlicer wird offen entwickelt. Bitte Fehler und Ideen als GitHub-Issues melden, damit sie nachverfolgt und von anderen gefunden werden können."), cls="eyebrow eyebrow--big")}
    <div class="contact-grid">
      {card("bug", t("Report a bug", "Fehler melden"), t("Found a problem? Help improve HybridSlicer with a detailed report: what you did, what happened, and the model if you can share it.", "Ein Problem gefunden? Helfen Sie mit einer genauen Meldung: was Sie getan haben, was passiert ist, und wenn möglich das Modell."), t("Report bug", "Fehler melden"), REPO + "/issues/new")}
      {card("bulb", t("Request a feature", "Funktion wünschen"), t("Have an idea? Share your suggestion and help shape what comes next.", "Eine Idee? Teilen Sie Ihren Vorschlag und gestalten Sie mit, was als Nächstes kommt."), t("Request feature", "Funktion wünschen"), REPO + "/issues/new")}
      {card("github", t("Contribute on GitHub", "Auf GitHub mitwirken"), t("Browse the source, review pull requests, or send your own on a feature/, fix/ or docs/ branch.", "Quellcode ansehen, Pull Requests prüfen oder eigene auf einem feature/-, fix/- oder docs/-Zweig schicken."), t("Open repository", "Repository öffnen"), REPO)}
    </div>
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head("Community", t("Join in", "Mitmachen"), t("Get help, share results, and keep the project going.", "Hilfe bekommen, Ergebnisse teilen und das Projekt am Laufen halten."), cls="eyebrow eyebrow--big")}
    <div class="contact-grid">
      {card("book", t("Read the manual", "Handbuch lesen"), t("Every feature explained with pictures, examples and hints.", "Jede Funktion erklärt, mit Bildern, Beispielen und Tipps."), t("Open the wiki", "Wiki öffnen"), c.url("/wiki/"))}
      {card("coffee", t("Support the project", "Projekt unterstützen"), t("HybridSlicer is free and made in spare time. A beer or a coffee helps keep it going.", "HybridSlicer ist kostenlos und entsteht in der Freizeit. Ein Bier oder Kaffee hilft, es am Laufen zu halten."), t("Buy me a coffee", "Kaffee spendieren"), COFFEE)}
      {card("translate", t("Help with translations", "Bei Übersetzungen helfen"), t("Improve the German, French and Spanish texts of the app — every line counts.", "Die deutschen, französischen und spanischen Texte der App verbessern — jede Zeile zählt."), t("See the texts", "Texte ansehen"), REPO + "/blob/main/src/i18n/translations.tsv")}
    </div>
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head(t("Contact", "Kontakt"), t("Reach us directly", "Direkt erreichen"), t("For everything that doesn't belong on GitHub.", "Für alles, was nicht auf GitHub gehört."), cls="eyebrow eyebrow--big")}
    <div class="contact-grid">
      {card("scale", t("Legal notice", "Impressum"), t("Postal address and email for formal and business inquiries. Please file bugs on GitHub so they can be tracked.", "Postanschrift und E-Mail für formelle und geschäftliche Anfragen. Fehler bitte auf GitHub melden, damit sie nachverfolgt werden."), t("Open Impressum", "Impressum öffnen"), c.url("/impressum/"))}
      {card("star", t("Partner Program", "Partnerprogramm"), t("Printer makers and material vendors: built-in presets for your printers, filaments and resins.", "Druckerhersteller und Materialanbieter: eingebaute Profile für Ihre Drucker, Filamente und Harze."), t("Explore the program", "Zum Programm"), pp)}
    </div>
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head(t("More ways to reach us", "Weitere Wege"), t("Specific requests", "Besondere Anliegen"), cls="eyebrow eyebrow--big")}
    <div class="contact-rows">{rows_html}</div>
  </div>
</section>
"""
    return (t("Contact HybridSlicer", "HybridSlicer kontaktieren"),
            t("How to report bugs, ask for features, help with translations or reach the HybridSlicer project.", "Wie Sie Fehler melden, Funktionen wünschen, bei Übersetzungen helfen oder das HybridSlicer-Projekt erreichen."), body, {})


# ================================================================ partner program
def partner(c, image_map, **_):
    t = c.t
    issue = REPO + "/issues/new?title="
    printer_link = issue + "Printer%20profiles%3A%20"
    material_link = issue + "Material%20profiles%3A%20"
    works = ["Marlin", "Klipper", "RepRapFirmware", "OctoPrint", "Moonraker", "PrusaLink", "Duet", "SL1", "CTB", "GOO", "Anycubic", "NanoDLP", "LUMEN"]
    group = "".join(f'<li class="partner-marquee__item">{icon("layers")}{w}</li>' for w in works)

    def program(kicker, title, text, points, status, link):
        lis = "".join(f"<li>{p}</li>" for p in points)
        return f'''<article class="program-card"><span class="program-kicker">{kicker}</span><h3>{title}</h3><p>{text}</p><ul class="dash-list">{lis}</ul>
<div class="program-status"><span class="program-kicker">{t("What it means", "Was es bedeutet")}</span><p>{status}</p><a class="btn btn-primary" href="{link}">{t("Start application", "Bewerbung starten")}</a></div></article>'''

    def aside(kicker, title, text, img, alt):
        w, h, url = image_map[img]
        return f'<aside class="preview-aside"><span class="eyebrow">{kicker}</span><h3>{title}</h3><p>{text}</p><img src="{url}" width="{w}" height="{h}" alt="{alt}" loading="lazy" decoding="async"></aside>'

    steps = [
        (t("Pick a program", "Programm wählen"), t("Choose printer profiles, material profiles, or both — each is reviewed on its own.", "Druckerprofile, Materialprofile oder beides wählen — jedes wird einzeln geprüft.")),
        (t("Prepare and submit", "Vorbereiten und einreichen"), t("Open a GitHub issue or pull request with the printer's limits and start/end scripts, or the material's temperatures and exposures.", "Ein GitHub-Issue oder einen Pull Request mit Grenzwerten und Start-/End-Skripten des Druckers oder Temperaturen und Belichtungen des Materials öffnen.")),
        (t("Review", "Prüfung"), t("The values are checked in the open; questions and test prints are discussed on the issue.", "Die Werte werden offen geprüft; Fragen und Testdrucke werden im Issue besprochen.")),
        (t("Ships", "Veröffentlicht"), t("Accepted presets ship with the next release and reach users through the app's update check.", "Angenommene Profile kommen mit der nächsten Version und erreichen Nutzer über die Update-Prüfung der App.")),
    ]
    steps_html = "".join(f'<article class="step-card"><span class="step-num">{i + 1:02d}</span><h3>{a}</h3><p>{b}</p></article>' for i, (a, b) in enumerate(steps))
    body = f"""
<header class="page-hero pp-hero">
  <div class="container">
    <span class="eyebrow">{t("Partner Program", "Partnerprogramm")}</span>
    <h1>{t("Get your printers and materials built into HybridSlicer", "Ihre Drucker und Materialien fest in HybridSlicer")}</h1>
    <p class="page-sub">{t("For printer makers, filament and resin vendors: <strong>ship ready-made printer presets</strong> or <strong>material profiles</strong> inside HybridSlicer, for filament and resin printing alike. The two programs are independent — choose the one that matches your goal, or apply for both.", "Für Druckerhersteller sowie Filament- und Resin-Anbieter: <strong>fertige Druckerprofile</strong> oder <strong>Materialprofile</strong> direkt in HybridSlicer — für Filament- und Resin-Druck. Beide Programme sind unabhängig — wählen Sie das passende oder bewerben Sie sich für beide.")}</p>
    <div class="pp-cta"><a class="btn btn-primary" href="{printer_link}">{t("Apply for printer profiles", "Druckerprofile einreichen")}</a><a class="btn btn-secondary" href="{material_link}">{t("Apply for material profiles", "Materialprofile einreichen")}</a></div>
    <p class="pp-note">{t("Both programs are free of charge and reviewed in the open on GitHub. A preset in HybridSlicer is not a certification of quality — every user should still print a small test first.", "Beide Programme sind kostenlos und werden offen auf GitHub geprüft. Ein Profil in HybridSlicer ist keine Qualitätszertifizierung — jeder sollte trotzdem zuerst einen kleinen Test drucken.")}</p>
  </div>
</header>
<section class="partner-marquee" aria-label="{t("Firmware and file types it works with", "Unterstützte Firmware und Dateitypen")}">
  <p class="partner-marquee__label">{t("Works with", "Arbeitet mit")}</p>
  <div class="partner-marquee__viewport"><div class="partner-marquee__track"><ul class="partner-marquee__group">{group}</ul><ul class="partner-marquee__group" aria-hidden="true">{group}</ul></div></div>
</section>
<section class="section">
  <div class="container">
    {section_head(t("Two independent programs", "Zwei unabhängige Programme"), t("Choose the program that matches your goal", "Wählen Sie das passende Programm"), t("Each program has its own meaning and review. Vendors may apply for one or submit separate applications for both.", "Jedes Programm hat eine eigene Bedeutung und Prüfung. Hersteller können sich für eines oder getrennt für beide bewerben."))}
    <div class="program-grid">
      {program(t("Program 01", "Programm 01"), t("Printer profiles", "Druckerprofile"), t("For makers who want their printers selectable in HybridSlicer — bed size, nozzles, firmware, start and end scripts.", "Für Hersteller, deren Drucker in HybridSlicer auswählbar sein sollen — Bettgröße, Düsen, Firmware, Start- und End-Skripte."), [t("Best for filament and resin printer makers.", "Ideal für Hersteller von Filament- und Resin-Druckern."), t("Tool changers and several nozzle sizes are supported.", "Werkzeugwechsler und mehrere Düsengrößen werden unterstützt."), t("Appears in the printer list and the printer library.", "Erscheint in der Druckerliste und der Druckerbibliothek.")], t("Your printer is in the built-in list, with your settings as its defaults.", "Ihr Drucker steht in der eingebauten Liste, mit Ihren Einstellungen als Vorgabe."), printer_link)}
      {program(t("Program 02", "Programm 02"), t("Material profiles", "Materialprofile"), t("For vendors who want their filaments and resins ready to pick — temperatures, flow, cooling, exposures and lift speeds.", "Für Anbieter, deren Filamente und Harze direkt wählbar sein sollen — Temperaturen, Fluss, Kühlung, Belichtung und Hubgeschwindigkeit."), [t("Best for filament and resin brands.", "Ideal für Filament- und Resin-Marken."), t("Resin profiles can be tied to the printers they were tested on.", "Resin-Profile lassen sich den getesteten Druckern zuordnen."), t("Updates reach users with each new release.", "Aktualisierungen erreichen Nutzer mit jeder neuen Version.")], t("Your materials are in the built-in list, named as you sell them.", "Ihre Materialien stehen in der eingebauten Liste, so benannt, wie Sie sie verkaufen."), material_link)}
    </div>
    {aside(t("Printer preview", "Drucker-Vorschau"), t("How a printer preset appears in HybridSlicer", "So erscheint ein Druckerprofil in HybridSlicer"), t("Your printer's limits, nozzles and scripts, ready to edit by anyone who owns it.", "Grenzwerte, Düsen und Skripte Ihres Druckers, für jeden Besitzer bearbeitbar."), "fdm-printer-editor.png", t("The printer editor in HybridSlicer", "Der Drucker-Editor in HybridSlicer"))}
    {aside(t("Material preview", "Material-Vorschau"), t("How a material profile appears in HybridSlicer", "So erscheint ein Materialprofil in HybridSlicer"), t("Temperatures, flow and cooling of your filament — chosen in one click.", "Temperaturen, Fluss und Kühlung Ihres Filaments — mit einem Klick gewählt."), "fdm-filament-editor.png", t("The filament editor in HybridSlicer", "Der Filament-Editor in HybridSlicer"))}
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head(t("Program comparison", "Programme im Vergleich"), t("Two programs, two different purposes", "Zwei Programme, zwei Zwecke"), t("Printer profiles make your machine selectable; material profiles make your filament or resin ready to print.", "Druckerprofile machen Ihr Gerät wählbar; Materialprofile machen Ihr Filament oder Harz druckfertig."))}
    <div class="compare-wrap"><table class="compare-table">
      <thead><tr><th>{t("Program", "Programm")}</th><th>{t("Best for", "Ideal für")}</th><th>{t("What you get", "Was Sie bekommen")}</th><th>{t("Where it appears", "Wo es erscheint")}</th><th>{t("Review focus", "Prüfschwerpunkt")}</th></tr></thead>
      <tbody>
        <tr><td>{t("Printer profiles", "Druckerprofile")}</td><td>{t("Printer makers, filament and resin", "Druckerhersteller, Filament und Resin")}</td><td>{t("A built-in printer with your defaults", "Ein eingebauter Drucker mit Ihren Vorgaben")}</td><td>{t("Printer list and library", "Druckerliste und Bibliothek")}</td><td>{t("Limits, scripts and file type", "Grenzwerte, Skripte und Dateityp")}</td></tr>
        <tr><td>{t("Material profiles", "Materialprofile")}</td><td>{t("Filament and resin brands", "Filament- und Resin-Marken")}</td><td>{t("Ready-to-pick materials", "Direkt wählbare Materialien")}</td><td>{t("Filament and resin lists", "Filament- und Resin-Listen")}</td><td>{t("Temperatures, exposures and tests", "Temperaturen, Belichtung und Tests")}</td></tr>
      </tbody></table></div>
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head(t("Application flow", "Ablauf"), t("From application to release in four steps", "In vier Schritten zur Veröffentlichung"))}
    <div class="steps-grid">{steps_html}</div>
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head(t("Status meaning", "Bedeutung"), t("What a built-in preset tells users — and what it does for you", "Was ein eingebautes Profil Nutzern sagt — und was es Ihnen bringt"), t("Both programs are reviewed, free and never sold — which is exactly why users learn to trust them.", "Beide Programme werden geprüft, sind kostenlos und nie käuflich — genau deshalb vertrauen Nutzer ihnen."))}
    <div class="meaning-grid">
      <article class="meaning-card"><h3>{t("Printer profiles", "Druckerprofile")}</h3><ul class="dash-list">
        <li>{t("Owners start with settings their printer was made for.", "Besitzer starten mit Einstellungen, für die ihr Drucker gebaut ist.")}</li>
        <li>{t("Fewer support questions about start scripts and limits.", "Weniger Supportfragen zu Start-Skripten und Grenzwerten.")}</li>
        <li>{t("Your printer shows up next to the printers people already know.", "Ihr Drucker erscheint neben den Druckern, die man schon kennt.")}</li>
        <li>{t("A preset is not a certification or a guarantee of print quality.", "Ein Profil ist keine Zertifizierung und keine Garantie für Druckqualität.")}</li>
      </ul></article>
      <article class="meaning-card"><h3>{t("Material profiles", "Materialprofile")}</h3><ul class="dash-list">
        <li>{t("Users print your material with the values you tested.", "Nutzer drucken Ihr Material mit den von Ihnen getesteten Werten.")}</li>
        <li>{t("Changes travel with each release — no files to email around.", "Änderungen kommen mit jeder Version — keine Dateien per E-Mail.")}</li>
        <li>{t("Fewer failed first prints with your material, and fewer support tickets.", "Weniger misslungene erste Drucke mit Ihrem Material und weniger Supportanfragen.")}</li>
        <li>{t("Users can still change every value for their own machine.", "Nutzer können jeden Wert für ihr eigenes Gerät weiter anpassen.")}</li>
      </ul></article>
    </div>
  </div>
</section>
<section class="section section--line">
  <div class="container">
    {section_head("FAQ", t("Common questions for vendors", "Häufige Fragen von Herstellern"))}
    {faq([
        (t("Do the programs need to be completed in order?", "Muss man die Programme nacheinander durchlaufen?"), t("No. They are independent; apply for one or both in any order.", "Nein. Sie sind unabhängig; bewerben Sie sich für eines oder beide in beliebiger Reihenfolge.")),
        (t("Do the programs cost anything?", "Kosten die Programme etwas?"), t("No. Both are free, and a place in the lists is never sold.", "Nein. Beide sind kostenlos, und ein Platz in den Listen wird nie verkauft.")),
        (t("What do I need to submit?", "Was muss ich einreichen?"), t("For printers: build volume, nozzles, firmware, limits and start/end scripts. For materials: temperatures, flow, cooling or the resin's exposures — ideally with a test print photo.", "Für Drucker: Bauraum, Düsen, Firmware, Grenzwerte und Start-/End-Skripte. Für Materialien: Temperaturen, Fluss, Kühlung oder die Belichtungswerte des Harzes — am besten mit Foto eines Testdrucks.")),
        (t("Can I start from an existing OrcaSlicer or Bambu Studio profile?", "Kann ich ein vorhandenes OrcaSlicer- oder Bambu-Studio-Profil verwenden?"), t("Yes — HybridSlicer reads those presets, and lists any setting that has no counterpart so it can be checked.", "Ja — HybridSlicer liest diese Profile und listet jede Einstellung ohne Gegenstück zur Prüfung auf.")),
        (t("Can a vendor apply for both programs?", "Kann sich ein Hersteller für beide Programme bewerben?"), t("Yes. Open one application for printer profiles and a separate one for material profiles.", "Ja. Öffnen Sie eine Bewerbung für Druckerprofile und eine eigene für Materialprofile.")),
        (t("Can a preset be changed or removed later?", "Kann ein Profil später geändert oder entfernt werden?"), t("Yes. Send an update the same way; presets that turn out to be wrong can be corrected or taken out in a later release.", "Ja. Schicken Sie eine Aktualisierung auf demselben Weg; Profile, die sich als falsch erweisen, können in einer späteren Version korrigiert oder entfernt werden.")),
        (t("How long does review take?", "Wie lange dauert die Prüfung?"), t("It depends on how complete the submission is; it's discussed on the GitHub issue.", "Das hängt davon ab, wie vollständig die Einreichung ist; es wird im GitHub-Issue besprochen.")),
    ])}
  </div>
</section>
<section class="section section--line">
  <div class="container"><div class="cta-box">
    <h2>{t("Ready to start?", "Bereit?")}</h2>
    <p>{t("Pick the program that matches what you want to ship. To join both, open a separate application for each.", "Wählen Sie das Programm, das zu Ihrem Vorhaben passt. Für beide öffnen Sie je eine eigene Bewerbung.")}</p>
    <div class="pp-cta"><a class="btn btn-primary" href="{printer_link}">{t("Printer profiles", "Druckerprofile")}</a><a class="btn btn-secondary" href="{material_link}">{t("Material profiles", "Materialprofile")}</a></div>
  </div></div>
</section>
"""
    return (t("Partner Program — HybridSlicer", "Partnerprogramm — HybridSlicer"),
            t("Printer makers and filament or resin vendors: get your printers and materials built into HybridSlicer as ready-made presets.", "Druckerhersteller und Filament- oder Resin-Anbieter: Drucker und Materialien als fertige Profile in HybridSlicer."), body, {})


# ================================================================ wiki (the manual and the changelog)
def wiki_shell(c, active, nav, article, toc, edit, more_tabs=""):
    """The documentation layout: a header with search, tabs (the manual, the changelog, then
    `more_tabs`), the sections on the left, the article, and a table of contents on the right.
    `active` is "manual" or "changelog"."""
    t = c.t
    tabs = [("/wiki/", t("Manual", "Handbuch"), "manual"), ("/changelog/", t("Changelog", "Änderungen"), "changelog")]
    current = ' class="is-active" aria-current="page"'
    tabs = "".join(f'<li><a{current if key == active else ""} href="{c.url(href)}">{label}</a></li>' for href, label, key in tabs) + more_tabs
    return f"""
<div class="wiki">
<a class="skip-link" href="#main">{t("Skip to content", "Zum Inhalt springen")}</a>
<header class="wiki-header">
  <div class="wiki-header__inner">
    <button class="icon-btn wiki-menu-btn" type="button" aria-label="{t("Sections", "Abschnitte")}">{icon("menu")}</button>
    <a class="wiki-header__brand" href="{c.url('/')}"><img src="/assets/icon-64.png" alt="" width="26" height="26">HybridSlicer Wiki</a>
    <search class="wiki-search" role="search"><label><span class="visually-hidden">{t("Search the sections", "Abschnitte durchsuchen")}</span>{icon("search")}<input type="search" placeholder="{t("Search", "Suchen")}" autocomplete="off"></label></search>
    <button class="icon-btn theme-toggle" type="button" data-theme-toggle aria-label="{t("Switch theme", "Hell oder dunkel")}">{icon("moon")}{icon("sun")}</button>
    <a class="wiki-header__repo" href="{REPO}">{icon("github")}<span>Jorgen-VikingGod/HybridSlicer</span></a>
  </div>
</header>
<nav class="wiki-tabs" aria-label="{t("Chapters", "Kapitel")}"><ul><li><a href="{c.url('/')}">{t("Home", "Startseite")}</a></li>{tabs}</ul></nav>
<main class="wiki-main" id="main">
  <nav class="wiki-nav" aria-label="{t("Sections", "Abschnitte")}"><ul>{nav}</ul></nav>
  <article class="wiki-article">{article}</article>
  <nav class="wiki-toc" aria-label="{t("Table of contents", "Inhalt")}"><h2>{t("Table of contents", "Inhalt")}</h2><ul>{toc}</ul></nav>
</main>
<footer class="wiki-footer"><div class="wiki-footer__inner"><span>© 2026 HybridSlicer · MIT / Apache-2.0</span><span><a href="{edit}">{t("Edit this page on GitHub", "Diese Seite auf GitHub bearbeiten")}</a> · <a href="{c.url('/impressum/')}">Impressum</a> · <a href="{c.url('/privacy/')}">{t("Privacy", "Datenschutz")}</a></span></div></footer>
</div>
"""


def english_only(c, what):
    if c.lang == "en":
        return ""
    return f'<p class="wiki-lang-note">{what} gibt es bisher nur auf Englisch. Die App selbst spricht Deutsch (Ansicht → Sprache).</p>'


def wiki(c, manual, **_):
    t = c.t
    html_body, heads = manual
    # Left: chapters (h1) with their sections (h2). Right: the chapters.
    nav, open_group = [], False
    for level, hid, text in heads[1:]:
        if level == 1:
            if open_group:
                nav.append("</ul></li>")
            nav.append(f'<li class="grp"><a href="#{hid}">{text}</a><ul>')
            open_group = True
        elif level == 2:
            if not open_group:
                nav.append('<li class="grp"><a href="#%s">%s</a><ul>' % (heads[0][1], t("Getting started", "Erste Schritte")))
                open_group = True
            nav.append(f'<li><a href="#{hid}">{text}</a></li>')
    if open_group:
        nav.append("</ul></li>")
    toc = "".join(f'<li><a href="#{hid}">{text}</a></li>' for level, hid, text in heads if level == 1)
    chapters = "".join(f'<li><a href="#{hid}">{text}</a></li>' for level, hid, text in heads[1:] if level == 1)
    body = wiki_shell(c, "manual", "".join(nav), english_only(c, "Das Handbuch") + html_body, toc, REPO + "/blob/main/docs/manual.md", chapters)
    return (t("HybridSlicer Wiki — the manual", "HybridSlicer Wiki — das Handbuch"),
            t("The HybridSlicer manual: every feature for filament and resin printing explained, with pictures, examples and hints.", "Das HybridSlicer-Handbuch: jede Funktion für Filament- und Resin-Druck erklärt, mit Bildern, Beispielen und Tipps."),
            body, {"chrome": False})


def changelog(c, releases, **_):
    t = c.t
    article, nav = [english_only(c, "Die Versionshinweise")], []
    article.append(f'<h1 id="changelog">{t("Changelog", "Änderungen")}</h1><p>{t("What changed in each release, newest first. The files of every release are on", "Was sich in jeder Version geändert hat, die neueste zuerst. Die Dateien jeder Version stehen auf")} <a href="{REPO}/releases">GitHub</a>.</p>')
    for i, (version, date, body) in enumerate(releases):
        hid = "v" + version.replace(".", "-")
        when = f'<p class="release-date"><time datetime="{date}">{date}</time> · <a href="{REPO}/releases/tag/v{version}">{t("Files on GitHub", "Dateien auf GitHub")}</a></p>' if date else ""
        article.append(f'<h1 id="{hid}" class="chapter">HybridSlicer {version}</h1>{when}{body}')
        nav.append(f'<li><a href="#{hid}">{version}</a></li>')
    # The newest few on the right, every release on the left.
    toc = "".join(nav[:8])
    body = wiki_shell(c, "changelog", '<li class="grp"><a href="#changelog">%s</a><ul>%s</ul></li>' % (t("Releases", "Versionen"), "".join(nav)),
                      "".join(article), toc, REPO + "/tree/main/release-notes")
    return (t("Changelog — HybridSlicer", "Änderungen — HybridSlicer"),
            t("What changed in each HybridSlicer release, from the first one to the newest.", "Was sich in jeder HybridSlicer-Version geändert hat, von der ersten bis zur neuesten."),
            body, {"chrome": False})


# ================================================================ legal pages
def impressum(c, **_):
    t = c.t
    body = f"""
<header class="page-hero"><div class="container"><span class="eyebrow">{t("Legal notice", "Rechtliches")}</span><h1>Impressum</h1>
<p class="page-sub">{t("Information according to § 5 DDG (German Digital Services Act).", "Angaben gemäß § 5 DDG.")}</p></div></header>
<section class="about-section"><div class="container legal-prose">
<h2>{t("Responsible for this site", "Verantwortlich")}</h2>
<p>Jürgen Könnemann<br>Franz-Joseph-Str. 11<br>{t("80801 Munich", "80801 München")}<br>{t("Germany", "Deutschland")}</p>
<h2>{t("Contact", "Kontakt")}</h2>
<p>{t("Email", "E-Mail")}: <a class="text-link" href="mailto:info@hybridslicer.de">info@hybridslicer.de</a></p>
<h2>{t("Responsible for content", "Verantwortlich für den Inhalt")}</h2>
<p>{t("Jürgen Könnemann, address as above (§ 18 para. 2 MStV).", "Jürgen Könnemann, Anschrift wie oben (§ 18 Abs. 2 MStV).")}</p>
<h2>Links</h2>
<p>{t("This site links to GitHub and other external sites. Their operators are responsible for their content.", "Diese Website verlinkt auf GitHub und andere externe Seiten. Für deren Inhalte sind die jeweiligen Betreiber verantwortlich.")}</p>
</div></section>
"""
    return ("Impressum — HybridSlicer", t("Legal notice of hybridslicer.de", "Impressum von hybridslicer.de"), body, {})


def privacy(c, **_):
    t = c.t
    body = f"""
<header class="page-hero"><div class="container"><span class="eyebrow">{t("Privacy", "Datenschutz")}</span><h1>{t("Privacy Policy", "Datenschutzerklärung")}</h1>
<p class="page-sub">{t("This site is a plain static website: no accounts, no cookies, no tracking, no ads.", "Diese Website ist eine einfache statische Seite: keine Konten, keine Cookies, kein Tracking, keine Werbung.")}</p></div></header>
<section class="about-section"><div class="container legal-prose">
<h2>{t("Who is responsible", "Verantwortlicher")}</h2>
<p>{t("Jürgen Könnemann — see the", "Jürgen Könnemann — siehe")} <a class="text-link" href="{c.url('/impressum/')}">Impressum</a>.</p>
<h2>{t("Hosting and server logs", "Hosting und Server-Logs")}</h2>
<p>{t("The site is hosted by Hostinger. When you open a page, the server records technical data such as your IP address, the time, the page and your browser in log files. This is needed to deliver the site and keep it secure (Art. 6 (1) f GDPR). The logs are deleted by the host after a short time.", "Die Website wird bei Hostinger gehostet. Beim Aufruf einer Seite speichert der Server technische Daten wie IP-Adresse, Zeitpunkt, aufgerufene Seite und Browser in Logdateien. Das ist für die Auslieferung und Sicherheit der Website nötig (Art. 6 Abs. 1 lit. f DSGVO). Die Logs werden vom Hoster nach kurzer Zeit gelöscht.")}</p>
<h2>{t("Fonts", "Schriften")}</h2>
<p>{t("All fonts are served from this server. No font service of a third party is contacted.", "Alle Schriften werden von diesem Server geladen. Es wird kein Schriftendienst eines Dritten kontaktiert.")}</p>
<h2>{t("Settings in your browser", "Einstellungen im Browser")}</h2>
<p>{t("Your choice of light or dark look and of language is kept in your browser's local storage. It never leaves your device and you can clear it at any time.", "Ihre Wahl von hellem oder dunklem Aussehen und der Sprache wird im lokalen Speicher Ihres Browsers abgelegt. Sie verlässt Ihr Gerät nie und lässt sich jederzeit löschen.")}</p>
<h2>{t("Version number from GitHub", "Versionsnummer von GitHub")}</h2>
<p>{t("To show the newest version and offer direct download links, the start page asks GitHub's public API (GitHub Inc., USA) for the latest release. Your browser connects to GitHub for this, so GitHub sees your IP address. Downloads themselves are served by GitHub too.", "Um die neueste Version zu zeigen und direkte Download-Links anzubieten, fragt die Startseite die öffentliche Schnittstelle von GitHub (GitHub Inc., USA) nach der neuesten Version. Ihr Browser verbindet sich dafür mit GitHub, das dabei Ihre IP-Adresse sieht. Auch die Downloads selbst liefert GitHub aus.")}</p>
<h2>{t("Your rights", "Ihre Rechte")}</h2>
<p>{t("You have the right to access, correct, delete and restrict the processing of your data, to object, and to complain to a data protection authority.", "Sie haben das Recht auf Auskunft, Berichtigung, Löschung und Einschränkung der Verarbeitung, auf Widerspruch sowie auf Beschwerde bei einer Datenschutzaufsichtsbehörde.")}</p>
</div></section>
"""
    return (t("Privacy Policy — HybridSlicer", "Datenschutzerklärung — HybridSlicer"), t("What hybridslicer.de stores and sends.", "Was hybridslicer.de speichert und sendet."), body, {})


def not_found(c):
    body = """
<header class="page-hero"><div class="container"><span class="eyebrow">404</span><h1>Page not found · Seite nicht gefunden</h1>
<p class="page-sub">This layer doesn't exist. Diese Schicht gibt es nicht.</p>
<div class="pp-cta"><a class="btn btn-primary" href="/">Home</a><a class="btn btn-secondary" href="/de/">Startseite</a></div></div></header>"""
    return ("404 — HybridSlicer", "Page not found", body, {})


ROUTES = [
    ("/", home),
    ("/about/", about),
    ("/wiki/", wiki),
    ("/changelog/", changelog),
    ("/contact/", contact),
    ("/partner-program/", partner),
    ("/impressum/", impressum),
    ("/privacy/", privacy),
]
