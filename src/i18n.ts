// Translations of the Virtual Machine: keys are the German texts, English is listed here.
// A change of language reloads the window. Placeholders {name} are replaced.

export type Lang = 'de' | 'en';
export type LangPref = Lang | 'system';

export const LANGUAGES: [Lang, string][] = [
  ['de', 'Deutsch'],
  ['en', 'English'],
];

const LANG_KEY = 'kizamubeam.lang';

function systemLang(): Lang {
  try {
    for (const l of navigator.languages ?? [navigator.language]) {
      if (l && l.toLowerCase().startsWith('de')) return 'de';
      if (l && l.toLowerCase().startsWith('en')) return 'en';
    }
  } catch {
    /* navigator not available */
  }
  return 'en';
}

function readPref(): LangPref {
  try {
    const v = localStorage.getItem(LANG_KEY);
    if (v === 'system' || v === 'de' || v === 'en') return v;
  } catch {
    /* storage not available */
  }
  return 'system';
}

let pref: LangPref = readPref();
export const lang: Lang = pref === 'system' ? systemLang() : pref;
if (typeof document !== 'undefined') document.documentElement.lang = lang;

export const langPref = () => pref;

export function setLangPref(p: LangPref): boolean {
  pref = p;
  try {
    localStorage.setItem(LANG_KEY, p);
  } catch {
    /* storage not available */
  }
  return (p === 'system' ? systemLang() : p) !== lang;
}

const EN: Record<string, string> = {
  'Nur in der Desktop-App': 'Desktop app only',
  'Die virtuelle Maschine läuft nur in der Desktop-App „KizamuBeam Virtual Machine“.': 'The virtual machine only runs in the desktop app “KizamuBeam Virtual Machine”.',
  Einstellungen: 'Settings',
  'Spuren löschen': 'Clear traces',
  'Gefahrene Wege und Brennspuren auf dem Bett entfernen': 'Remove travel paths and burn marks from the bed',
  Zurücksetzen: 'Reset',
  'Steuerung zurücksetzen (Strg-X): hält an und leert alle Puffer': 'Reset the controller (Ctrl-X): stops and clears all buffers',
  'Aus/Ein': 'Power cycle',
  'Maschine aus- und wieder einschalten: Der Kopf bleibt stehen, die Position beginnt dort bei 0': 'Switch the machine off and on: the head stays where it is and its position starts at 0 there',
  Zustand: 'State',
  'Maschine (MPos)': 'Machine (MPos)',
  'Werkstück (WPos)': 'Work (WPos)',
  'Kopf tatsächlich': 'Actual head',
  Vorschub: 'Feed',
  Laser: 'Laser',
  Overrides: 'Overrides',
  Planer: 'Planner',
  'Air Assist': 'Air assist',
  Ausgänge: 'Outputs',
  Referenziert: 'Homed',
  Laufzeit: 'Run time',
  ja: 'yes',
  nein: 'no',
  aus: 'off',
  Verbindungen: 'Connections',
  'Noch keine Verbindung.': 'No connection yet.',
  Konsole: 'Console',
  'Statusabfragen zeigen': 'Show status queries',
  'Befehl senden, z. B. $$ oder G0 X10': 'Send a command, e.g. $$ or G0 X10',
  Senden: 'Send',
  Hinweise: 'Notices',
  'Eilgänge zeigen': 'Show rapids',
  'Ansicht einpassen (Doppelklick)': 'Fit view (double-click)',
  'Hier verbinden': 'Connect here',
  'Aus KizamuBeam: Laser → Geräte → Neues Gerät → Vorlage „KizamuBeam Virtual Machine“. Andere Programme: als GRBL- bzw. FluidNC-Gerät über das Netzwerk (Telnet) mit dieser Adresse.':
    'From KizamuBeam: Laser → Devices → New device → template “KizamuBeam Virtual Machine”. Other programs: as a GRBL or FluidNC device over the network (Telnet) at this address.',
  Telnet: 'Telnet',
  WebSocket: 'WebSocket',
  ausgeschaltet: 'off',
  'Verbindung #{c} hat mehr gesendet, als in den Empfangspuffer ({n} Bytes) passt. Eine echte Steuerung würde Zeichen verlieren.':
    'Connection #{c} sent more than fits into the receive buffer ({n} bytes). A real controller would lose characters.',
  'Der Kopf ist bei X {x} / Y {y} gegen den Rahmen gefahren. Eine echte Maschine verliert dabei Schritte; die gemeldete Position stimmt danach nicht mehr.':
    'The head ran into the frame at X {x} / Y {y}. A real machine loses steps there; the reported position is wrong afterwards.',
  'ALARM:1 – Endschalter während der Fahrt ausgelöst': 'ALARM:1 – limit switch triggered during motion',
  'ALARM:2 – Ziel außerhalb des Fahrwegs (weiche Grenzen)': 'ALARM:2 – target outside the travel (soft limits)',
  'ALARM:3 – während der Bewegung zurückgesetzt, Position evtl. verloren': 'ALARM:3 – reset during motion, position may be lost',
  'ALARM:{n}': 'ALARM:{n}',
  Steuerung: 'Controller',
  Firmware: 'Firmware',
  Maschinenprofil: 'Machine profile',
  Seriell: 'Serial',
  Motoren: 'Motors',
  an: 'on',
  'Gerätevorlage laden …': 'Load device preset …',
  'Gerätevorlage nicht übernommen: {e}': 'Device preset not taken over: {e}',
  'Motoren aus nach (s ohne Bewegung, 0 = nie)': 'Motors off after (s without motion, 0 = never)',
  'Motoren aus löscht Position und Werkstück-Nullpunkt (Snapmaker Ray)': 'Motors off clears position and work origin (Snapmaker Ray)',
  'Zeichen über den Empfangspuffer hinaus gehen verloren': 'Characters beyond the receive buffer are lost',
  'Die Motoren wurden abgeschaltet; diese Firmware vergisst dabei Maschinenposition und Werkstück-Nullpunkt (G10/G92). Nach dem Einschalten der Motoren stimmt die Position nicht mehr.': 'The motors were switched off; this firmware then forgets machine position and work origin (G10/G92). After the motors come back on the position is wrong.',
  'Serieller Port (USB)': 'Serial port (USB)',
  'Virtueller serieller Port': 'Virtual serial port',
  Baudrate: 'Baud rate',
  'Öffnen des Ports startet die Steuerung neu (DTR-Reset wie bei Arduino/ESP32)': 'Opening the port restarts the controller (DTR reset like Arduino/ESP32)',
  'Nur unter macOS und Linux. Unter macOS lässt sich auf einem virtuellen Port keine Baudrate einstellen; die Prüfung der Baudrate gibt es daher nur unter Linux.': 'macOS and Linux only. macOS cannot set a baud rate on a virtual port, so the baud rate check exists on Linux only.',
  'Telnet-Verbindungen höchstens (0 = beliebig)': 'Max. Telnet connections (0 = any)',
  'Eine weitere Telnet-Verbindung wurde abgewiesen: Die Maschine nimmt höchstens {n} gleichzeitig an.': 'Another Telnet connection was refused: the machine accepts at most {n} at a time.',
  'Verbindung #{c} nutzt eine andere Baudrate als die Steuerung ({n} Baud). Eine echte Maschine liefert dann nur Zeichensalat.': 'Connection #{c} uses another baud rate than the controller ({n} baud). A real machine only returns garbage then.',
  Profil: 'Profile',
  'Nicht am echten Gerät geprüft: Die Werte stammen aus Dokumentation und Quelltext.': 'Not checked on a real device: the values come from documentation and source code.',
  'Fahrweg (mm)': 'Travel (mm)',
  'Höchstgeschwindigkeit (mm/min)': 'Max. speed (mm/min)',
  'Beschleunigung (mm/s²)': 'Acceleration (mm/s²)',
  'Junction Deviation (mm)': 'Junction deviation (mm)',
  'S-Wert für 100 %': 'S value for 100 %',
  'Laser-Modus ($32): Laser nur bei G1/G2/G3 an, M4 passt die Leistung an': 'Laser mode ($32): laser only on during G1/G2/G3, M4 adapts the power',
  'Endschalter vorhanden (Referenzfahrt $H)': 'Limit switches present (homing $H)',
  'Nach dem Einschalten erst referenzieren (must_home)': 'Require homing after power-on (must_home)',
  'Weiche Grenzen ($20)': 'Soft limits ($20)',
  'Harte Grenzen ($21)': 'Hard limits ($21)',
  'Empfangspuffer (Bytes)': 'Receive buffer (bytes)',
  'Plätze im Planer': 'Planner blocks',
  'Status mit Maschinenkoordinaten (MPos)': 'Status with machine coordinates (MPos)',
  'Pufferstand im Status (Bf)': 'Buffer state in status (Bf)',
  Netzwerk: 'Network',
  'Telnet-Port': 'Telnet port',
  'WebSocket-Port': 'WebSocket port',
  'Auch aus dem Netzwerk erreichbar (sonst nur von diesem Rechner)': 'Reachable from the network (otherwise only from this computer)',
  'Adresse im Netzwerk: {ip}': 'Network address: {ip}',
  'Ports unter 1024 (z. B. Telnet 23) brauchen unter Linux Administratorrechte, unter macOS und Windows nicht.': 'Ports below 1024 (e.g. Telnet 23) need administrator rights on Linux, not on macOS and Windows.',
  Abbrechen: 'Cancel',
  Speichern: 'Save',
  'Port {p} ist ungültig.': 'Port {p} is invalid.',
  'Gespeichert.': 'Saved.',
  'Version {v}': 'Version {v}',
  Bett: 'Bed',
  'Material': 'Material',
  'Material einlegen': 'Place material',
  'durchgeschnitten': 'cut through',
  'Noch kein Material eingelegt. Gelaserte Linien brennen sich dann in Echtzeit ein.': 'No material placed yet. Once placed, lasered lines burn into it in real time.',
  'Aussehen': 'Look',
  'Breite (mm)': 'Width (mm)',
  'Tiefe (mm)': 'Depth (mm)',
  'Dicke (mm)': 'Thickness (mm)',
  'Lage X (mm)': 'Position X (mm)',
  'Lage Y (mm)': 'Position Y (mm)',
  'Drehung (°)': 'Rotation (°)',
  'Lage = vordere linke Ecke vor dem Drehen; gedreht wird um die Mitte. Eine neue Größe beginnt mit unbearbeitetem Material.': 'Position = front left corner before rotating; rotation is about the centre. A new size starts with unprocessed material.',
  'Abbrand entfernen': 'Remove burns',
  'Herausnehmen': 'Take out',
  'Material entfernen': 'Remove material',
  '{name}: {n} Teil(e) hängen noch fest, der Schnitt geht nicht überall ganz durch.': '{name}: {n} part(s) still hang on, the cut does not go all the way through everywhere.',
  '{n} ausgeschnitten': '{n} cut out',
  '{n} hängt fest': '{n} still hanging',
  'Noch nichts ausgeschnitten. Ausgeschnittene Teile lassen sich hier herausnehmen und ansehen.': 'Nothing cut out yet. Cut-out parts can be taken out and inspected here.',
  'Zurücklegen': 'Put back',
  'Rückseite zeigen': 'Show the back',
  'Umdrehen': 'Turn over',
  'Ansehen': 'Inspect',
  'Restmaterial': 'Leftover',
  'Teil': 'Part',
  'und {n} weitere kleine Teile': 'and {n} more small parts',
  'Teil bei X {x} / Y {y} hängt noch fest: der Schnitt geht nicht überall ganz durch (orange markiert).': 'Part at X {x} / Y {y} still hangs on: the cut does not go all the way through everywhere (marked orange).',
  'Ausgeschnitten': 'Cut out',
  'Alle zurücklegen': 'Put all back',
  'Alle Teile herausnehmen': 'Take all parts out',
  'Doppelklick auf ein Teil in der 3D-Ansicht nimmt es heraus oder legt es zurück.': 'Double-click a part in the 3D view to take it out or put it back.',
  'Laserleistung (W, optisch)': 'Laser power (W, optical)',
  'Material ziehen verschiebt es, mit Umschalt drehen, mit Alt ohne Raster. Ansicht: linke Maustaste dreht, rechte verschiebt, Rad zoomt.': 'Drag material to move it, with Shift to rotate, with Alt without snapping. View: left mouse button orbits, right pans, wheel zooms.',
  'Material ziehen verschiebt es, mit Umschalt drehen, mit Alt ohne Raster.': 'Drag material to move it, with Shift to rotate, with Alt without snapping.',
  Seitenleiste: 'Sidebar',
  'Seitenleiste ein-/ausblenden ({key})': 'Show/hide the sidebar ({key})',
  'Breite ziehen, Doppelklick setzt sie zurück': 'Drag to resize, double-click resets the width',
  Rechts: 'Right',
  Links: 'Left',
  'Einklappen/Ausklappen': 'Collapse/expand',
  Design: 'Theme',
  'Design: wie das System': 'Theme: same as the system',
  'Design: hell': 'Theme: light',
  'Design: dunkel': 'Theme: dark',
  Sprache: 'Language',
  'Wie das System': 'Same as the system',
  Maschine: 'Machine',
  Kamera: 'Camera',
  'Die Kamera ist ausgeschaltet (Einstellungen → Kamera).': 'The camera is switched off (Settings → Camera).',
  'Stream (MJPEG)': 'Stream (MJPEG)',
  Einzelbild: 'Single image',
  Montage: 'Mount',
  'am Laserkopf': 'on the laser head',
  'fest über dem Bett': 'fixed above the bed',
  Bild: 'Image',
  Zuschauer: 'Viewers',
  'In KizamuBeam: Fenster „Kamera“ → Kamera „Netzwerk-Kamera“ mit der Stream-Adresse. Die Kamera sieht, was gelasert wurde, aber keine Fahrwege.':
    'In KizamuBeam: “Camera” window → camera “Network camera” with the stream address. The camera sees what was lasered, but no travel paths.',
  'Kamera-Port': 'Camera port',
  'Bildgröße (Pixel)': 'Image size (pixels)',
  'Bilder pro Sekunde': 'Frames per second',
  'Linsenverzeichnung (%)': 'Lens distortion (%)',
  'Telnet, WebSocket und Kamera brauchen verschiedene Ports.': 'Telnet, WebSocket and camera need different ports.',
  Hell: 'Light',
  Dunkel: 'Dark',
  Ansicht: 'View',
  'Strg+B': 'Ctrl+B',
  Ruida: 'Ruida',
  'Ruida (DSP)': 'Ruida (DSP)',
  'Datenport (UDP)': 'Data port (UDP)',
  'Tastenport (UDP)': 'Keypad port (UDP)',
  Maschinennullpunkt: 'Machine origin',
  'Verwürfelung (Magic)': 'Scrambling (magic)',
  'hinten rechts': 'back right',
  'hinten links': 'back left',
  'vorne links': 'front left',
  'vorne rechts': 'front right',
  'Programme wie LightBurn oder RDWorks verbinden sich mit Ruida-Steuerungen immer über die Ports 50200 und 50207. Die Verwürfelung stellt sich selbst ein, sobald das Programm nach der Karten-ID fragt.':
    'Programs such as LightBurn or RDWorks always talk to Ruida controllers on ports 50200 and 50207. The scrambling adjusts itself as soon as the program asks for the card ID.',
  'Daten- und Tastenport von Ruida müssen verschieden sein.': 'The Ruida data and keypad ports must differ.',
  // Material looks and groups
  'Sperrholz Pappel': 'Poplar plywood',
  'Sperrholz Birke': 'Birch plywood',
  Buche: 'Beech',
  Eiche: 'Oak',
  Nussbaum: 'Walnut',
  Kirsche: 'Cherry',
  Bambus: 'Bamboo',
  MDF: 'MDF',
  Karton: 'Cardboard',
  Papier: 'Paper',
  Kork: 'Cork',
  Leder: 'Leather',
  Schiefer: 'Slate',
  Granit: 'Granite',
  'Acryl klar': 'Clear acrylic',
  'Acryl farbig': 'Colored acrylic',
  'Acryl deckend': 'Opaque acrylic',
  Glas: 'Glass',
  'Aluminium eloxiert': 'Anodized aluminum',
  Edelstahl: 'Stainless steel',
  Einfarbig: 'Solid color',
  Holz: 'Wood',
  'Platten und Papier': 'Boards and paper',
  Stein: 'Stone',
  'Kunststoff und Glas': 'Plastic and glass',
  Metall: 'Metal',
  Sonstiges: 'Other',
};

export function t(de: string, vars?: Record<string, string | number>): string {
  let s = lang === 'de' ? de : (EN[de] ?? de);
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}
