//! Firmware front end of the GRBL family (GRBL 1.1 and FluidNC): how bytes become lines and real-time
//! commands, what the controller answers (ok/error:N, status reports, $ commands, [ESP] commands) and
//! which settings it shows. Motion, planner and laser stay in `machine.rs` and are shared by all
//! firmware families.

use super::*;
use crate::config::Firmware;
use crate::gcode::{self, err, Motion, Spindle};

/// Real-time commands (handled at once, even in the middle of a line)
fn is_realtime(b: u8) -> bool {
    matches!(
        b,
        b'?' | b'!' | b'~' | 0x18 | 0x84 | 0x85 | 0x87 | 0x90..=0x9E | 0xA0 | 0xA1
    )
}

impl Machine {
    pub(super) fn grbl_welcome(&self) -> String {
        match self.cfg.firmware {
            Firmware::Grbl => "Grbl 1.1h ['$' for help]".into(),
            Firmware::GrblEsp32 => "Grbl 1.3a ['$' for help]".into(),
            Firmware::Grblhal => "GrblHAL 1.1f ['$' or '$HELP' for help]".into(),
            Firmware::Fluidnc => {
                format!("Grbl 3.7 [FluidNC v{FLUIDNC_VERSION} (KizamuBeam VM) '$' for help]")
            }
        }
    }

    /// Bytes received on a connection: real-time commands at once, the rest into the line buffer
    pub(super) fn grbl_input(&mut self, id: ClientId, bytes: &[u8]) {
        for &b in bytes {
            if is_realtime(b) {
                self.realtime(id, b);
                continue;
            }
            if b == b'\r' {
                continue;
            }
            let rx_max = self.cfg.rx_buffer;
            let c = self.clients.get_mut(&id).unwrap();
            if c.lossy && c.rx_used >= rx_max {
                // serial interrupt with a full buffer: the character is gone (newlines too, so
                // two lines run together)
                if !c.overflow_warned {
                    c.overflow_warned = true;
                    self.warn("rxOverflow", Some(id));
                }
                continue;
            }
            if b == b'\n' {
                let raw = std::mem::take(&mut c.partial);
                // GRBL drops non-ASCII (umlauts in comments); so do we
                let line: String = raw
                    .iter()
                    .filter(|b| b.is_ascii())
                    .map(|&b| b as char)
                    .collect();
                c.lines.push_back(line);
            } else {
                c.partial.push(b);
            }
            c.rx_used += 1;
            if c.rx_used > rx_max && !c.overflow_warned && id != LOCAL {
                c.overflow_warned = true;
                self.warn("rxOverflow", Some(id));
            }
        }
    }

    fn realtime(&mut self, id: ClientId, b: u8) {
        match b {
            b'?' => {
                let st = self.grbl_status_report(id);
                self.events.push(Event::Console {
                    client: id,
                    dir: "out",
                    text: st.clone(),
                    status: true,
                });
                self.out.push(Out {
                    to: Some(id),
                    text: st,
                });
                return;
            }
            b'!' => {
                if matches!(self.state, State::Run | State::Jog) {
                    self.hold = true;
                    if self.state == State::Jog {
                        self.jog_cancel = true;
                    } else {
                        self.state = State::Hold;
                    }
                }
            }
            b'~' => {
                if self.state == State::Hold {
                    self.hold = false;
                    self.state = if self.queue.is_empty() {
                        State::Idle
                    } else {
                        State::Run
                    };
                } else if self.state == State::Sleep {
                } else if self.hold && !self.jog_cancel {
                    self.hold = false;
                }
            }
            0x18 => self.soft_reset(),
            0x85 => {
                if self.state == State::Jog {
                    self.jog_cancel = true;
                    self.hold = true;
                }
            }
            0x90 => self.ovr[0] = 100,
            0x91 => self.ovr[0] = (self.ovr[0] + 10).min(200),
            0x92 => self.ovr[0] = self.ovr[0].saturating_sub(10).max(10),
            0x93 => self.ovr[0] = (self.ovr[0] + 1).min(200),
            0x94 => self.ovr[0] = self.ovr[0].saturating_sub(1).max(10),
            0x95 => self.ovr[1] = 100,
            0x96 => self.ovr[1] = 50,
            0x97 => self.ovr[1] = 25,
            0x99 => self.ovr[2] = 100,
            0x9A => self.ovr[2] = (self.ovr[2] + 10).min(200),
            0x9B => self.ovr[2] = self.ovr[2].saturating_sub(10).max(10),
            0x9C => self.ovr[2] = (self.ovr[2] + 1).min(200),
            0x9D => self.ovr[2] = self.ovr[2].saturating_sub(1).max(10),
            0xA0 => {
                self.active.flood = !self.active.flood;
                self.modal.flood = self.active.flood;
            }
            0xA1 => {
                self.active.mist = !self.active.mist;
                self.modal.mist = self.active.mist;
            }
            _ => {}
        }
        let name = match b {
            b'!' => "!".to_string(),
            b'~' => "~".to_string(),
            0x18 => "Ctrl-X".to_string(),
            b => format!("0x{b:02X}"),
        };
        self.events.push(Event::Console {
            client: id,
            dir: "rt",
            text: name,
            status: false,
        });
    }

    pub(super) fn grbl_status_report(&mut self, id: ClientId) -> String {
        let wco = self.wco();
        let busy = !matches!(self.state, State::Idle | State::Alarm(_));
        let free_blocks = self.cfg.planner_blocks.saturating_sub(self.queue.len());
        let mask = self.cfg.status_mask;
        let ovr = self.ovr;
        let acc = {
            let mut a = String::new();
            match self.active.spindle {
                Spindle::Cw => a.push('S'),
                Spindle::Ccw => a.push('C'),
                Spindle::Off => {}
            }
            if self.active.flood {
                a.push('F');
            }
            if self.active.mist {
                a.push('M');
            }
            a
        };
        let feed = (self.speed * 60.0).round();
        let s = if self.active.spindle == Spindle::Off {
            0.0
        } else {
            self.active.s
        };
        let mut r = format!("<{}", self.state_name());
        if mask & 1 == 1 {
            r += &format!("|MPos:{}", vec3(self.pos));
        } else {
            r += &format!("|WPos:{}", vec3(sub(self.pos, wco)));
        }
        let c = self.clients.entry(id).or_default();
        if mask & 2 == 2 {
            r += &format!(
                "|Bf:{},{}",
                free_blocks,
                self.cfg.rx_buffer.saturating_sub(c.rx_used)
            );
        }
        r += &format!("|FS:{},{}", feed, s.round());
        let refresh = if busy { 30 } else { 10 };
        if c.wco_count == 0 || c.last_wco != wco {
            c.wco_count = refresh;
            c.last_wco = wco;
            r += &format!("|WCO:{}", vec3(wco));
            if c.ov_count == 0 {
                c.ov_count = 1;
            }
        } else {
            c.wco_count -= 1;
            if c.ov_count == 0 || c.last_ov != ovr {
                c.ov_count = refresh;
                c.last_ov = ovr;
                r += &format!("|Ov:{},{},{}", ovr[0], ovr[1], ovr[2]);
                if !acc.is_empty() {
                    r += &format!("|A:{acc}");
                }
            } else {
                c.ov_count -= 1;
            }
        }
        r.push('>');
        r
    }

    pub(super) fn grbl_line(&mut self, id: ClientId, raw: &str) {
        let trimmed = raw.trim();
        // longest line the firmware accepts (LINE_BUFFER_SIZE - 1)
        let max = match self.cfg.firmware {
            Firmware::Grbl => 80,
            Firmware::GrblEsp32 | Firmware::Fluidnc => 255,
            Firmware::Grblhal => 256,
        };
        let reply = if raw.len() > max {
            Reply::Err(err::OVERFLOW)
        } else if trimmed.starts_with('$') {
            self.system(id, trimmed)
        } else if trimmed.starts_with("[ESP") {
            self.esp(trimmed)
        } else {
            let cleaned = gcode::clean(trimmed);
            if cleaned.is_empty() {
                Reply::Ok(vec![])
            } else {
                self.gcode_line(id, &cleaned)
            }
        };
        match reply {
            Reply::Ok(lines) => {
                for l in lines {
                    self.send(Some(id), l);
                }
                if self.pending.is_empty() {
                    self.send(Some(id), "ok");
                } else {
                    self.pending_client = Some(id);
                }
            }
            Reply::Deferred => {
                if let Some(c) = self.clients.get_mut(&id) {
                    c.wait_idle = true;
                }
            }
            Reply::Err(SOFT_LIMIT_ALARM) => {
                self.alarm(2);
            }
            Reply::Err(code) => self.send(Some(id), format!("error:{code}")),
        }
    }

    fn system(&mut self, id: ClientId, line: &str) -> Reply {
        let fluid = self.cfg.firmware == Firmware::Fluidnc;
        // ESP32 firmwares know motor commands ($MD/$ME) and [ESP…] commands
        let esp32 = matches!(self.cfg.firmware, Firmware::Fluidnc | Firmware::GrblEsp32);
        let busy = !matches!(self.state, State::Idle | State::Alarm(_));
        let upper = line.to_ascii_uppercase();
        if let Some(j) = upper.strip_prefix("$J=") {
            return self.jog(j);
        }
        match upper.as_str() {
            "$" => {
                return Reply::Ok(vec![
                    "[HLP:$$ $# $G $I $N $x=val $Nx=line $J=line $SLP $C $X $H ~ ! ? ctrl-x]"
                        .into(),
                ])
            }
            "$$" => {
                if busy {
                    return Reply::Err(err::IDLE_ERROR);
                }
                return Reply::Ok(self.settings_list());
            }
            "$#" => {
                let mut l = Vec::new();
                for (i, o) in self.g5x.iter().enumerate() {
                    l.push(format!("[G{}:{}]", 54 + i, vec3(*o)));
                }
                l.push(format!("[G28:{}]", vec3(self.predef[0])));
                l.push(format!("[G30:{}]", vec3(self.predef[1])));
                l.push(format!("[G92:{}]", vec3(self.g92)));
                l.push("[TLO:0.000]".into());
                l.push("[PRB:0.000,0.000,0.000:0]".into());
                return Reply::Ok(l);
            }
            "$G" => {
                let m = &self.modal;
                let motion = match m.motion {
                    Motion::Rapid => "G0",
                    Motion::Linear => "G1",
                    Motion::ArcCw => "G2",
                    Motion::ArcCcw => "G3",
                    Motion::None => "G80",
                };
                let sp = match m.spindle {
                    Spindle::Off => "M5",
                    Spindle::Cw => "M3",
                    Spindle::Ccw => "M4",
                };
                let cool = match (m.mist, m.flood) {
                    (false, false) => "M9".to_string(),
                    (true, false) => "M7".into(),
                    (false, true) => "M8".into(),
                    (true, true) => "M7 M8".into(),
                };
                let f = if m.inches { m.feed / 25.4 } else { m.feed };
                return Reply::Ok(vec![format!(
                    "[GC:{} G{} G17 {} {} G94 {} {} T0 F{} S{}]",
                    motion,
                    54 + m.wcs,
                    if m.inches { "G20" } else { "G21" },
                    if m.absolute { "G90" } else { "G91" },
                    sp,
                    cool,
                    f,
                    m.s
                )]);
            }
            "$I" => {
                return Reply::Ok(match self.cfg.firmware {
                    Firmware::Grbl => vec!["[VER:1.1h.20190825:KizamuBeam Virtual Machine]".into(), format!("[OPT:VL,{},{}]", self.cfg.planner_blocks, self.cfg.rx_buffer + 1)],
                    Firmware::GrblEsp32 => vec![
                        "[VER:1.3a.20210424:KizamuBeam Virtual Machine]".into(),
                        format!("[OPT:VNMZHSL,{},{}]", self.cfg.planner_blocks, self.cfg.rx_buffer + 1),
                    ],
                    Firmware::Grblhal => vec![
                        "[VER:1.1f.20240414:KizamuBeam Virtual Machine]".into(),
                        format!("[OPT:VNMSL,{},{},3,0]", self.cfg.planner_blocks, self.cfg.rx_buffer + 1),
                        "[NEWOPT:ENUMS,RT+,HOME,SED]".into(),
                        "[FIRMWARE:grblHAL]".into(),
                    ],
                    Firmware::Fluidnc => vec![
                        format!("[VER:3.7 FluidNC v{FLUIDNC_VERSION}:]"),
                        "[OPT:PHW]".into(),
                        "[MSG: Machine: KizamuBeam Virtual Machine]".into(),
                        "[MSG: Mode=STA:SSID=virtual:Status=Connected:IP=127.0.0.1:MAC=00-00-00-00-00-00]".into(),
                    ],
                });
            }
            "$N" => return Reply::Ok(vec!["$N0=".into(), "$N1=".into()]),
            "$C" => {
                if busy {
                    return Reply::Err(err::IDLE_ERROR);
                }
                if matches!(self.state, State::Alarm(_)) {
                    return Reply::Err(err::SYSTEM_GC_LOCK);
                }
                if self.check_mode {
                    self.check_mode = false;
                    self.soft_reset();
                    return Reply::Ok(vec!["[MSG:Disabled]".into()]);
                }
                self.check_mode = true;
                return Reply::Ok(vec!["[MSG:Enabled]".into()]);
            }
            "$X" | "$ALARM/DISABLE" => {
                if let State::Alarm(_) = self.state {
                    self.state = State::Idle;
                    return Reply::Ok(vec!["[MSG:Caution: Unlocked]".into()]);
                }
                return Reply::Ok(vec![]);
            }
            "$H" | "$HOME" => return self.home(),
            "$SLP" | "$SLEEP" => {
                self.motors_off();
                self.state = State::Sleep;
                return Reply::Ok(vec!["[MSG:Sleeping]".into()]);
            }
            "$RST=$" | "$RST=#" | "$RST=*" => {
                if busy {
                    return Reply::Err(err::IDLE_ERROR);
                }
                if upper != "$RST=#" {
                    let d = Config::default();
                    let keep = self.cfg.clone();
                    self.cfg = Config {
                        firmware: keep.firmware,
                        profile: keep.profile,
                        telnet_enabled: keep.telnet_enabled,
                        telnet_port: keep.telnet_port,
                        ws_enabled: keep.ws_enabled,
                        ws_port: keep.ws_port,
                        lan: keep.lan,
                        ..d
                    };
                    self.events.push(Event::ConfigChanged);
                }
                if upper != "$RST=$" {
                    self.g5x = [[0.0; 3]; 6];
                    self.g92 = [0.0; 3];
                    self.predef = [[0.0; 3]; 2];
                }
                return Reply::Ok(vec![]);
            }
            _ => {}
        }
        if esp32 {
            match upper.as_str() {
                "$MD" | "$MOTORS/DISABLE" => {
                    if busy {
                        return Reply::Err(err::IDLE_ERROR);
                    }
                    self.motors_off();
                    return Reply::Ok(vec![]);
                }
                "$ME" | "$MOTORS/ENABLE" => {
                    self.motors_on = true;
                    self.still = 0.0;
                    return Reply::Ok(vec![]);
                }
                _ => {}
            }
        }
        if fluid {
            match upper.as_str() {
                "$CD" | "$CONFIG/DUMP" => return Reply::Ok(self.config_yaml()),
                "$CONFIG/FILENAME" => {
                    return Reply::Ok(vec!["$Config/Filename=config.yaml".into()])
                }
                "$SS" | "$STARTUP/SHOW" => {
                    return Reply::Ok(vec![
                        format!(
                            "[MSG:INFO: FluidNC v{FLUIDNC_VERSION} (KizamuBeam Virtual Machine)]"
                        ),
                        "[MSG:INFO: Machine KizamuBeam Virtual Machine]".into(),
                    ])
                }
                "$BYE" => {
                    self.power_cycle();
                    return Reply::Ok(vec![]);
                }
                "$SD/LIST" | "$LOCALFS/LIST" | "$FILES/LISTGCODE" | "$SD/STATUS" => {
                    self.send(Some(id), "[MSG:ERR: No SD card]");
                    return Reply::Err(60);
                }
                _ => {}
            }
            if let Some(path) = line.strip_prefix("$/") {
                return self.fluid_setting(path);
            }
        }
        // $n=value
        if let Some((k, v)) = line[1..].split_once('=') {
            if let Ok(n) = k.parse::<u32>() {
                if busy {
                    return Reply::Err(err::IDLE_ERROR);
                }
                let Ok(v) = v.trim().parse::<f64>() else {
                    return Reply::Err(err::BAD_NUMBER_FORMAT);
                };
                if v < 0.0 {
                    return Reply::Err(err::NEGATIVE_VALUE);
                }
                return match self.set_setting(n, v) {
                    Ok(()) => Reply::Ok(vec![]),
                    Err(e) => Reply::Err(e),
                };
            }
        }
        Reply::Err(err::INVALID_STATEMENT)
    }

    fn esp(&mut self, line: &str) -> Reply {
        match self.cfg.firmware {
            Firmware::Fluidnc => {}
            Firmware::GrblEsp32 => {
                if line.to_ascii_uppercase().starts_with("[ESP800]") {
                    return Reply::Ok(vec![format!(
                        "FW version:1.3a # FW target:grbl-embedded # FW HW:Direct SD # primary sd:/sd # secondary sd:none # authentication:no # webcommunication: Sync: {} # hostname:kizamubeam-vm # axis:3",
                        self.cfg.ws_port
                    )]);
                }
                return Reply::Ok(vec![]);
            }
            _ => return Reply::Err(err::EXPECTED_COMMAND_LETTER),
        }
        if line.to_ascii_uppercase().starts_with("[ESP800]") {
            return Reply::Ok(vec![format!(
                "FW version: FluidNC v{FLUIDNC_VERSION} # FW target:grbl-embedded # FW HW:Direct SD # primary sd:none # secondary sd:none # authentication:no # webcommunication: Sync: {} # hostname:kizamubeam-vm # axis:3",
                self.cfg.ws_port
            )]);
        }
        Reply::Ok(vec![])
    }

    fn jog(&mut self, rest: &str) -> Reply {
        if matches!(self.state, State::Alarm(_)) {
            return Reply::Err(err::SYSTEM_GC_LOCK);
        }
        if !matches!(self.state, State::Idle | State::Jog) {
            return Reply::Err(err::IDLE_ERROR);
        }
        let cleaned = gcode::clean(rest);
        let Ok(words) = gcode::words(&cleaned) else {
            return Reply::Err(err::INVALID_JOG_COMMAND);
        };
        let mut absolute = self.modal.absolute;
        let mut inches = self.modal.inches;
        let mut g53 = false;
        let mut axes = [None; 3];
        let mut f = None;
        for w in &words {
            let code = (w.value * 10.0).round() as i64;
            match (w.letter, w.value) {
                ('G', _) if code == 900 => absolute = true,
                ('G', _) if code == 910 => absolute = false,
                ('G', _) if code == 200 => inches = true,
                ('G', _) if code == 210 => inches = false,
                ('G', _) if code == 530 => g53 = true,
                ('X', v) => axes[0] = Some(v),
                ('Y', v) => axes[1] = Some(v),
                ('Z', v) => axes[2] = Some(v),
                ('F', v) => f = Some(v),
                _ => return Reply::Err(err::INVALID_JOG_COMMAND),
            }
        }
        let Some(f) = f else {
            return Reply::Err(err::UNDEFINED_FEED_RATE);
        };
        let unit = if inches { 25.4 } else { 1.0 };
        let wco = self.wco();
        let base = self.plan_pos;
        let mut to = base;
        for i in 0..3 {
            if let Some(v) = axes[i] {
                let v = v * unit;
                to[i] = if g53 {
                    v
                } else if absolute {
                    v + wco[i]
                } else {
                    base[i] + v
                };
            }
        }
        if self.cfg.soft_limits && !self.in_bed(to) {
            return Reply::Err(err::TRAVEL_EXCEEDED);
        }
        if let Some(Item::Move(mut mv)) = self.make_move(base, to, f * unit, false) {
            mv.jog = true;
            self.pending.push_back(Item::Move(mv));
            self.plan_pos = to;
            self.fill_queue();
        }
        Reply::Ok(vec![])
    }

    fn settings_list(&self) -> Vec<String> {
        let c = &self.cfg;
        let b = |v: bool| if v { 1 } else { 0 };
        let mut l = vec![
            "$0=10".to_string(),
            "$1=25".into(),
            "$2=0".into(),
            "$3=0".into(),
            "$4=0".into(),
            "$5=0".into(),
            "$6=0".into(),
            format!("$10={}", c.status_mask),
            format!("$11={}", f3(c.junction_dev)),
            format!("$12={}", f3(c.arc_tolerance)),
            "$13=0".into(),
            format!("$20={}", b(c.soft_limits)),
            format!("$21={}", b(c.hard_limits)),
            format!("$22={}", b(c.homing)),
            "$23=0".into(),
            "$24=25.000".into(),
            format!("$25={}", f3(c.homing_rate)),
            "$26=250".into(),
            "$27=1.000".into(),
            format!("$30={}", c.s_max),
            "$31=0".into(),
            format!("$32={}", b(c.laser_mode)),
            "$100=80.000".into(),
            "$101=80.000".into(),
            "$102=80.000".into(),
        ];
        l.push(format!("$110={}", f3(c.max_rate)));
        l.push(format!("$111={}", f3(c.max_rate)));
        l.push(format!("$112={}", f3(c.max_rate)));
        l.push(format!("$120={}", f3(c.accel)));
        l.push(format!("$121={}", f3(c.accel)));
        l.push(format!("$122={}", f3(c.accel)));
        l.push(format!("$130={}", f3(c.bed_w)));
        l.push(format!("$131={}", f3(c.bed_h)));
        l.push("$132=50.000".into());
        l
    }

    fn set_setting(&mut self, n: u32, v: f64) -> Result<(), u8> {
        let on = v != 0.0;
        let c = &mut self.cfg;
        match n {
            0..=6 | 13 | 23 | 24 | 26 | 27 | 31 | 100..=102 | 112 | 122 | 132 => {}
            10 => c.status_mask = v as u32 & 3,
            11 => c.junction_dev = v,
            12 => c.arc_tolerance = v,
            20 => {
                if on && !c.homing {
                    return Err(err::SOFT_LIMIT_ERROR);
                }
                c.soft_limits = on
            }
            21 => c.hard_limits = on,
            22 => c.homing = on,
            25 => c.homing_rate = v,
            30 => c.s_max = v,
            32 => c.laser_mode = on,
            110 | 111 => c.max_rate = v,
            120 | 121 => c.accel = v,
            130 => c.bed_w = v,
            131 => c.bed_h = v,
            _ => return Err(err::INVALID_STATEMENT),
        }
        c.sanitize();
        self.events.push(Event::ConfigChanged);
        Ok(())
    }

    /// FluidNC: read $/path or set $/path=value
    fn fluid_setting(&mut self, path: &str) -> Reply {
        let (key, val) = match path.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), Some(v.trim().to_string())),
            None => (path.trim().to_ascii_lowercase(), None),
        };
        let c = &self.cfg;
        let axis = |k: &str| -> Option<(usize, String)> {
            let rest = k.strip_prefix("axes/")?;
            let (ax, r) = rest.split_once('/')?;
            let i = ["x", "y", "z"].iter().position(|a| *a == ax)?;
            Some((i, r.to_string()))
        };
        let b = |v: bool| if v { "true" } else { "false" }.to_string();
        let cur: Option<String> = match key.as_str() {
            "name" => Some("KizamuBeam Virtual Machine".into()),
            "start/must_home" => Some(b(c.must_home)),
            "laser/speed_map" => Some(format!("0=0.000% {}=100.000%", c.s_max)),
            k => axis(k).and_then(|(i, r)| match r.as_str() {
                "max_travel_mm" => Some(f3([c.bed_w, c.bed_h, 50.0][i])),
                "max_rate_mm_per_min" => Some(f3(c.max_rate)),
                "acceleration_mm_per_sec2" => Some(f3(c.accel)),
                "soft_limits" => Some(b(c.soft_limits)),
                "homing/seek_mm_per_min" => Some(f3(c.homing_rate)),
                "motor0/hard_limits" => Some(b(c.hard_limits)),
                "steps_per_mm" => Some("80.000".into()),
                _ => None,
            }),
        };
        let Some(cur) = cur else {
            return Reply::Err(err::INVALID_STATEMENT);
        };
        let Some(val) = val else {
            return Reply::Ok(vec![format!("$/{}={}", key, cur)]);
        };
        if !matches!(self.state, State::Idle | State::Alarm(_)) {
            return Reply::Err(err::IDLE_ERROR);
        }
        let num = val.parse::<f64>().ok();
        let flag = matches!(
            val.to_ascii_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        );
        let c = &mut self.cfg;
        match key.as_str() {
            "start/must_home" => c.must_home = flag,
            k => {
                if let Some((i, r)) = axis(k) {
                    match (r.as_str(), num) {
                        ("max_travel_mm", Some(v)) if i == 0 => c.bed_w = v,
                        ("max_travel_mm", Some(v)) if i == 1 => c.bed_h = v,
                        ("max_rate_mm_per_min", Some(v)) => c.max_rate = v,
                        ("acceleration_mm_per_sec2", Some(v)) => c.accel = v,
                        ("homing/seek_mm_per_min", Some(v)) => c.homing_rate = v,
                        ("soft_limits", _) => c.soft_limits = flag,
                        ("motor0/hard_limits", _) => c.hard_limits = flag,
                        (_, None)
                            if !matches!(r.as_str(), "soft_limits" | "motor0/hard_limits") =>
                        {
                            return Reply::Err(err::BAD_NUMBER_FORMAT)
                        }
                        _ => {}
                    }
                }
            }
        }
        c.sanitize();
        self.events.push(Event::ConfigChanged);
        Reply::Ok(vec![])
    }

    /// FluidNC $CD: configuration as YAML (as KizamuBeam parses it)
    fn config_yaml(&self) -> Vec<String> {
        let c = &self.cfg;
        let b = |v: bool| if v { "true" } else { "false" };
        let limit = if c.homing { "gpio.35:low" } else { "NO_PIN" };
        let mut y = vec![
            "name: KizamuBeam Virtual Machine".to_string(),
            "board: Virtual".into(),
            "stepping:".into(),
            "  engine: Timed".into(),
            "axes:".into(),
            "  shared_stepper_disable_pin: NO_PIN".into(),
        ];
        for (ax, travel) in [("x", c.bed_w), ("y", c.bed_h)] {
            y.push(format!("  {ax}:"));
            y.push("    steps_per_mm: 80.000".into());
            y.push(format!("    max_rate_mm_per_min: {}", f3(c.max_rate)));
            y.push(format!("    acceleration_mm_per_sec2: {}", f3(c.accel)));
            y.push(format!("    max_travel_mm: {}", f3(travel)));
            y.push(format!("    soft_limits: {}", b(c.soft_limits)));
            y.push("    homing:".into());
            y.push("      cycle: 1".into());
            y.push("      positive_direction: false".into());
            y.push("      mpos_mm: 0.000".into());
            y.push(format!("      seek_mm_per_min: {}", f3(c.homing_rate)));
            y.push("    motor0:".into());
            y.push(format!("      limit_neg_pin: {limit}"));
            y.push(format!("      hard_limits: {}", b(c.hard_limits)));
        }
        y.extend([
            "start:".to_string(),
            format!("  must_home: {}", b(c.must_home)),
            "coolant:".into(),
            "  flood_pin: gpio.2".into(),
            "  mist_pin: NO_PIN".into(),
            "Laser:".into(),
            "  pwm_hz: 5000".into(),
            "  output_pin: gpio.16".into(),
            "  enable_pin: NO_PIN".into(),
            format!("  speed_map: 0=0.000% {}=100.000%", c.s_max),
            "  tool_num: 0".into(),
            "  off_on_alarm: true".into(),
        ]);
        y
    }
}
