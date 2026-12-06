// Bridge to the controller in Rust (src-tauri/src/lib.rs). Outside the desktop app there is no
// machine; the window then only shows a notice.

/** same names as `fw` in KizamuBeam's device presets */
export type Firmware = 'grbl' | 'grblesp32' | 'grblhal' | 'fluidnc';

export interface Config {
  /** machine profile the values came from (only a label) */
  profile: string;
  firmware: Firmware;
  bedW: number;
  bedH: number;
  maxRate: number;
  accel: number;
  junctionDev: number;
  arcTolerance: number;
  sMax: number;
  laserMode: boolean;
  homing: boolean;
  mustHome: boolean;
  homingRate: number;
  softLimits: boolean;
  hardLimits: boolean;
  rxBuffer: number;
  plannerBlocks: number;
  statusMask: number;
  telnetEnabled: boolean;
  telnetPort: number;
  /** most Telnet connections at once, 0 = any */
  telnetMaxClients: number;
  wsEnabled: boolean;
  wsPort: number;
  /** virtual serial port (pseudo terminal, macOS/Linux) */
  serialEnabled: boolean;
  serialBaud: number;
  /** opening the port restarts the controller (DTR auto-reset) */
  serialResetOnOpen: boolean;
  /** on a serial line characters beyond the receive buffer are lost */
  serialDropOverflow: boolean;
  /** motors switch off after this many seconds standing still (0 = never) */
  motorsOffAfterS: number;
  /** switching the motors off resets machine position and work offset (Snapmaker Ray) */
  motorsOffResetsPosition: boolean;
  lan: boolean;
  /** optical laser power at 100 % in W (for burning the virtual material) */
  laserWatts: number;
  /** virtual camera: HTTP server with MJPEG stream and single images */
  cameraEnabled: boolean;
  cameraPort: number;
  cameraMount: 'fixed' | 'head';
  cameraWidth: number;
  cameraHeight: number;
  cameraFps: number;
  /** barrel distortion: shift at the image corner in % of the half diagonal */
  cameraLens: number;
  /** Ruida DSP emulation over UDP (data port, keypad port) */
  ruidaEnabled: boolean;
  ruidaPort: number;
  ruidaJogPort: number;
  /** scramble value expected first (0x88 on most cards); a card ID query switches it */
  ruidaMagic: number;
  /** corner of the Ruida machine origin */
  ruidaOrigin: 'topRight' | 'topLeft' | 'bottomLeft' | 'bottomRight';
}

export interface Snapshot {
  state: string;
  mpos: [number, number, number];
  wpos: [number, number, number];
  wco: [number, number, number];
  head: [number, number];
  feed: number;
  s: number;
  spindle: 'M3' | 'M4' | 'M5';
  laserOn: boolean;
  power: number;
  ovr: [number, number, number];
  flood: boolean;
  mist: boolean;
  outputs: number;
  plannerUsed: number;
  plannerSize: number;
  homed: boolean;
  motorsOn: boolean;
  alarm: number | null;
  jobTime: number;
  running: boolean;
}

export type VmEvent =
  | { type: 'console'; client: number; dir: 'in' | 'out' | 'rt'; text: string; status: boolean }
  | { type: 'warning'; code: 'rxOverflow' | 'frameHit' | 'clientRejected' | 'baudMismatch' | 'positionReset'; client: number | null; x: number; y: number }
  | { type: 'alarm'; code: number }
  | { type: 'configChanged' };

export interface ClientInfo {
  id: number;
  kind: 'telnet' | 'ws' | 'serial' | 'ruida';
  addr: string;
}

export interface Poll {
  snapshot: Snapshot;
  events: VmEvent[];
  /** 7 numbers per segment: x0, y0, x1, y1, power, duration, rapid */
  segments: number[];
  clients: ClientInfo[];
  /** someone watches the camera, so images should be rendered */
  cameraWanted: boolean;
  cameraViewers: number;
}

/** named settings that make the VM behave like a certain device (src-tauri/core/profiles/) */
export interface Profile {
  /** same as the id of KizamuBeam's device preset */
  id: string;
  vendor: string;
  name: string;
  /** compared with a real device (otherwise taken from documentation and source code) */
  verified: boolean;
  source: string;
  config: Partial<Config>;
}

type Res = { Ok: string } | { Err: string } | null;
export interface ServerInfo {
  telnet: Res;
  ws: Res;
  camera: Res;
  ruida: Res;
  serial: Res;
}

export const hasNative = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function invoke<T>(cmd: string, args?: Record<string, unknown> | Uint8Array): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export const api = {
  poll: () => invoke<Poll>('vm_poll'),
  config: () => invoke<Config>('vm_config'),
  profiles: () => invoke<Profile[]>('vm_profiles'),
  /** settings `config` would have with profile `id` (nothing is applied) */
  profileConfig: (id: string, config: Config) => invoke<Config>('vm_profile_config', { id, config }),
  /** KizamuBeam device preset (JSON text) → imported profiles, one per variant */
  importPreset: (json: string) => invoke<Profile[]>('vm_import_preset', { json }),
  setConfig: (config: Config) => invoke<ServerInfo>('vm_set_config', { config }),
  serverInfo: () => invoke<ServerInfo>('vm_server_info'),
  restartServers: () => invoke<ServerInfo>('vm_restart_servers'),
  send: (line: string) => invoke<void>('vm_send', { line }),
  realtime: (byte: number) => invoke<void>('vm_realtime', { byte }),
  powerCycle: () => invoke<void>('vm_power_cycle'),
  lanAddresses: () => invoke<string[]>('vm_lan_addresses'),
  /** camera image as JPEG (sent as raw body) */
  cameraFrame: (jpeg: Uint8Array) => invoke<void>('vm_camera_frame', jpeg),
};
