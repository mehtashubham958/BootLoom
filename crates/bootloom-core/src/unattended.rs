use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnattendedParams {
    pub username: String,
    pub password: String,
    pub hostname: String,
    pub timezone: String,
    pub wifi_ssid: Option<String>,
    pub wifi_password: Option<String>,
    #[serde(default = "default_true")]
    pub win11_bypass_tpm_ram_sb: bool,
    #[serde(default = "default_true")]
    pub win11_bypass_nro: bool,
    #[serde(default)]
    pub disable_bitlocker: bool,
    #[serde(default)]
    pub disable_telemetry_bloat: bool,
    #[serde(default)]
    pub run_post_install_ps1: bool,
}

fn default_true() -> bool {
    true
}

fn strip_controls_keep_space(input: &str) -> String {
    input.chars().filter(|&c| c >= ' ' && c != '\x7f').collect()
}

/// Escape `&`, `<`, `>`, `"`, `'` and strip ASCII control chars for safe XML element/attribute text.
pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if c < ' ' || c == '\x7f' {
            continue;
        }
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Produce a safely double-quoted YAML scalar string.
pub fn yaml_quote(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for c in input.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' || c == '\x7f' => {}
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Produce a POSIX shell single-quoted token (`'...'`).
pub fn shell_single_quote(input: &str) -> String {
    let clean = strip_controls_keep_space(input);
    let mut out = String::with_capacity(clean.len() + 2);
    out.push('\'');
    for c in clean.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

fn encode_base64(bytes: &[u8]) -> String {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn crypt_b64_from_24bit(b2: u8, b1: u8, b0: u8, n: usize, out: &mut String) {
    const CRYPT_B64: &[u8; 64] =
        b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut w = ((b2 as u32) << 16) | ((b1 as u32) << 8) | (b0 as u32);
    for _ in 0..n {
        out.push(CRYPT_B64[(w & 0x3f) as usize] as char);
        w >>= 6;
    }
}

/// Pure-Rust POSIX SHA-512 `crypt(3)` (`$6$salt$digest`, 5000 rounds) for Linux Subiquity & Kickstart.
pub fn sha512_crypt_with_salt(password: &str, salt: &str) -> String {
    if password.starts_with("$6$") || password.starts_with("$5$") || password.starts_with("$y$") {
        return password.to_string();
    }
    let clean_salt: String = salt
        .chars()
        .take_while(|&c| c != '$')
        .filter(|&c| c == '.' || c == '/' || c.is_ascii_alphanumeric())
        .take(16)
        .collect();
    let salt_bytes = clean_salt.as_bytes();
    let key = password.as_bytes();
    let k_len = key.len();
    let s_len = salt_bytes.len();

    let mut ctx_b = Sha512::new();
    ctx_b.update(key);
    ctx_b.update(salt_bytes);
    ctx_b.update(key);
    let b_res = ctx_b.finalize();

    let mut ctx_a = Sha512::new();
    ctx_a.update(key);
    ctx_a.update(salt_bytes);

    let mut cnt = k_len;
    while cnt > 64 {
        ctx_a.update(&b_res[..]);
        cnt -= 64;
    }
    ctx_a.update(&b_res[..cnt]);

    let mut bit = k_len;
    while bit > 0 {
        if (bit & 1) != 0 {
            ctx_a.update(&b_res[..]);
        } else {
            ctx_a.update(key);
        }
        bit >>= 1;
    }
    let mut alt_res = ctx_a.finalize();

    let mut ctx_dp = Sha512::new();
    for _ in 0..k_len {
        ctx_dp.update(key);
    }
    let dp_res = ctx_dp.finalize();
    let mut p_bytes = Vec::with_capacity(k_len);
    let mut rem = k_len;
    while rem > 64 {
        p_bytes.extend_from_slice(&dp_res[..]);
        rem -= 64;
    }
    p_bytes.extend_from_slice(&dp_res[..rem]);

    let mut ctx_ds = Sha512::new();
    for _ in 0..(16usize + alt_res[0] as usize) {
        ctx_ds.update(salt_bytes);
    }
    let ds_res = ctx_ds.finalize();
    let mut s_bytes = Vec::with_capacity(s_len);
    let mut rem_s = s_len;
    while rem_s > 64 {
        s_bytes.extend_from_slice(&ds_res[..]);
        rem_s -= 64;
    }
    s_bytes.extend_from_slice(&ds_res[..rem_s]);

    for round in 0..5000usize {
        let mut c = Sha512::new();
        if (round & 1) != 0 {
            c.update(&p_bytes);
        } else {
            c.update(&alt_res[..]);
        }
        if round % 3 != 0 {
            c.update(&s_bytes);
        }
        if round % 7 != 0 {
            c.update(&p_bytes);
        }
        if (round & 1) != 0 {
            c.update(&alt_res[..]);
        } else {
            c.update(&p_bytes);
        }
        alt_res = c.finalize();
    }

    let mut out = format!("$6${clean_salt}$");
    const PERM: [(usize, usize, usize); 21] = [
        (0, 21, 42),
        (22, 43, 1),
        (44, 2, 23),
        (3, 24, 45),
        (25, 46, 4),
        (47, 5, 26),
        (6, 27, 48),
        (28, 49, 7),
        (50, 8, 29),
        (9, 30, 51),
        (31, 52, 10),
        (53, 11, 32),
        (12, 33, 54),
        (34, 55, 13),
        (56, 14, 35),
        (15, 36, 57),
        (37, 58, 16),
        (59, 17, 38),
        (18, 39, 60),
        (40, 61, 19),
        (62, 20, 41),
    ];
    for (i2, i1, i0) in PERM {
        crypt_b64_from_24bit(alt_res[i2], alt_res[i1], alt_res[i0], 4, &mut out);
    }
    crypt_b64_from_24bit(0, 0, alt_res[63], 2, &mut out);
    out
}

/// Generate a salted POSIX SHA-512 `crypt(3)` digest (`$6$...`) for plaintext Linux passwords.
pub fn sha512_crypt(password: &str) -> String {
    const CRYPT_B64: &[u8; 64] =
        b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0xA5A5_5A5A);
    let mut h = Sha512::new();
    h.update(seed.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(password.as_bytes());
    let digest = h.finalize();
    let salt: String = digest[..16]
        .iter()
        .map(|&b| CRYPT_B64[(b & 0x3f) as usize] as char)
        .collect();
    sha512_crypt_with_salt(password, &salt)
}

fn sanitize_hostname_token(raw: &str, default_val: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(63)
        .collect();
    if cleaned.is_empty() {
        default_val.to_string()
    } else {
        cleaned
    }
}

fn ps_encoded_wifi_command(ssid: &str, psk: Option<&str>) -> String {
    let clean_ssid = strip_controls_keep_space(ssid);
    let ssid_xml = xml_escape(&clean_ssid);
    let hex_ssid: String = clean_ssid.as_bytes().iter().map(|b| format!("{b:02X}")).collect();
    let auth_block = match psk.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pass) => format!(
            "<MSM><security><authEncryption><authentication>WPA2PSK</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey></security></MSM>",
            xml_escape(pass)
        ),
        None => "<MSM><security><authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption></security></MSM>".to_string(),
    };
    let wlan_xml = format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{ssid_xml}</name><SSIDConfig><SSID><hex>{hex_ssid}</hex><name>{ssid_xml}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode>{auth_block}</WLANProfile>"
    );
    let ps_script = format!(
        "$p = Join-Path $env:TEMP 'bootloom-wifi.xml'; [IO.File]::WriteAllText($p, @'\n{wlan_xml}\n'@, [Text.Encoding]::UTF8); netsh wlan add profile filename=$p; Remove-Item $p -Force -ErrorAction SilentlyContinue"
    );
    let utf16_le: Vec<u8> = ps_script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let b64 = encode_base64(&utf16_le);
    format!("powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand {b64}")
}

pub fn generate_autounattend_xml(p: &UnattendedParams) -> String {
    let lab_config = if p.win11_bypass_tpm_ram_sb {
        r#"
  <settings pass="windowsPE">
    <component name="Microsoft-Windows-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <RunSynchronous>
        <RunSynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>1</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassTPMCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>2</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassSecureBootCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>3</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassRAMCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
      </RunSynchronous>
    </component>
  </settings>"#
    } else {
        ""
    };

    let mut first_logon_cmds = Vec::new();
    let mut order = 1;
    if p.disable_bitlocker {
        first_logon_cmds.push(format!(
            r#"        <SynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>{order}</Order>
          <CommandLine>reg add HKLM\SYSTEM\CurrentControlSet\Control\BitLocker /v PreventDeviceEncryption /t REG_DWORD /d 1 /f</CommandLine>
        </SynchronousCommand>"#
        ));
        order += 1;
    }
    if p.disable_telemetry_bloat {
        for cmdline in [
            r"reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection /v AllowTelemetry /t REG_DWORD /d 0 /f",
            r"reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent /v DisableWindowsConsumerFeatures /t REG_DWORD /d 1 /f",
            r"reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v OneDriveSetup /f",
        ] {
            first_logon_cmds.push(format!(
                r#"        <SynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>{order}</Order>
          <CommandLine>{cmdline}</CommandLine>
        </SynchronousCommand>"#
            ));
            order += 1;
        }
    }
    if let Some(ssid) = p.wifi_ssid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let cmd = ps_encoded_wifi_command(ssid, p.wifi_password.as_deref());
        first_logon_cmds.push(format!(
            r#"        <SynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>{order}</Order>
          <CommandLine>{cmd}</CommandLine>
        </SynchronousCommand>"#
        ));
        order += 1;
    }
    if p.run_post_install_ps1 {
        let raw_cmd = r#"powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-Volume | Where-Object { $_.DriveLetter -and (Test-Path \"$($_.DriveLetter):\BootLoom-Apps\post-install.ps1\") } | ForEach-Object { & \"$($_.DriveLetter):\BootLoom-Apps\post-install.ps1\" }""#;
        first_logon_cmds.push(format!(
            r#"        <SynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>{order}</Order>
          <CommandLine>{}</CommandLine>
        </SynchronousCommand>"#,
            xml_escape(raw_cmd)
        ));
    }

    let nro_cmd = if first_logon_cmds.is_empty() {
        String::new()
    } else {
        format!(
            "\n      <FirstLogonCommands>\n{}\n      </FirstLogonCommands>",
            first_logon_cmds.join("\n")
        )
    };

    let tz_xml = if p.timezone.trim().is_empty() {
        String::new()
    } else {
        format!("\n      <TimeZone>{}</TimeZone>", xml_escape(p.timezone.trim()))
    };
    let user_xml = if p.username.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"
      <UserAccounts>
        <LocalAccounts>
          <LocalAccount wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
            <Name>{user}</Name>
            <Group>Administrators</Group>
            <Password><Value>{pass}</Value><PlainText>true</PlainText></Password>
          </LocalAccount>
        </LocalAccounts>
      </UserAccounts>"#,
            user = xml_escape(p.username.trim()),
            pass = xml_escape(&p.password)
        )
    };

        let mut spec_components = String::new();
    let mut spec_order = 1;
    if !p.hostname.trim().is_empty() {
        spec_components.push_str(&format!(
            r#"
    <component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <ComputerName>{}</ComputerName>
    </component>"#,
            xml_escape(p.hostname.trim())
        ));
    }
    let mut spec_cmds = Vec::new();
    if p.win11_bypass_nro {
        spec_cmds.push(format!(
            r#"        <RunSynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>{spec_order}</Order>
          <Path>reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v BypassNRO /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>"#
        ));
        spec_order += 1;
    }
    if p.disable_bitlocker {
        spec_cmds.push(format!(
            r#"        <RunSynchronousCommand wcm:action="add" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
          <Order>{spec_order}</Order>
          <Path>reg add HKLM\SYSTEM\CurrentControlSet\Control\BitLocker /v PreventDeviceEncryption /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>"#
        ));
    }
    if !spec_cmds.is_empty() {
        spec_components.push_str(&format!(
            r#"
    <component name="Microsoft-Windows-Deployment" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <RunSynchronous>
{}
      </RunSynchronous>
    </component>"#,
            spec_cmds.join("\n")
        ));
    }
    let specialize_xml = if spec_components.is_empty() {
        String::new()
    } else {
        format!("\n  <settings pass=\"specialize\">{spec_components}\n  </settings>")
    };

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend">{lab_config}{specialize_xml}
  <settings pass="oobeSystem">
    <component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">{tz_xml}{user_xml}
      <OOBE>
        <HideEULAPage>true</HideEULAPage>
        <ProtectYourPC>3</ProtectYourPC>
      </OOBE>{nro_cmd}
    </component>
  </settings>
</unattend>"#,
        lab_config = lab_config,
        specialize_xml = specialize_xml,
        tz_xml = tz_xml,
        user_xml = user_xml,
        nro_cmd = nro_cmd
    )
}

pub fn generate_ubuntu_autoinstall(p: &UnattendedParams) -> String {
    let host = sanitize_hostname_token(&p.hostname, "ubuntu-host");
    let user = if p.username.trim().is_empty() { "ubuntu" } else { p.username.trim() };
    let tz = if p.timezone.trim().is_empty() { "UTC" } else { p.timezone.trim() };

    let pass_line = if p.password.is_empty() {
        String::new()
    } else {
        format!("\n    password: {}", yaml_quote(&sha512_crypt(&p.password)))
    };

    let wifi_block = if let Some(ssid) = p.wifi_ssid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        match p.wifi_password.as_deref().filter(|s| !s.is_empty()) {
            Some(psk) => format!(
                "\n  network:\n    version: 2\n    wifis:\n      wl0:\n        match:\n          name: \"wl*\"\n        dhcp4: true\n        access-points:\n          {}:\n            password: {}",
                yaml_quote(ssid),
                yaml_quote(psk)
            ),
            None => format!(
                "\n  network:\n    version: 2\n    wifis:\n      wl0:\n        match:\n          name: \"wl*\"\n        dhcp4: true\n        access-points:\n          {}: {{}}",
                yaml_quote(ssid)
            ),
        }
    } else {
        String::new()
    };

    let late_cmd = if p.run_post_install_ps1 {
        r#"
  late-commands:
    - curtin in-target --target=/target -- sh -c 'mkdir -p /tmp/bl && for p in /dev/sd*[0-9] /dev/nvme*p[0-9] /dev/mmcblk*p[0-9] /dev/vd*[0-9]; do [ -b "$p" ] || continue; if mount "$p" /tmp/bl 2>/dev/null; then if [ -f /tmp/bl/BootLoom-Apps/setup.sh ]; then sh /tmp/bl/BootLoom-Apps/setup.sh; umount /tmp/bl 2>/dev/null || true; break; fi; umount /tmp/bl 2>/dev/null || true; fi; done'"#
    } else {
        ""
    };

    format!(
        r#"#cloud-config
autoinstall:
  version: 1
  identity:
    hostname: {host}
    username: {user}{pass_line}
  timezone: {tz}
  ssh:
    install-server: true{wifi_block}{late_cmd}
"#,
        host = yaml_quote(&host),
        user = yaml_quote(user),
        pass_line = pass_line,
        tz = yaml_quote(tz),
        wifi_block = wifi_block,
        late_cmd = late_cmd
    )
}

pub fn generate_kickstart_cfg(p: &UnattendedParams) -> String {
    let host = sanitize_hostname_token(&p.hostname, "fedora-host");
    let user_clean: String = if p.username.trim().is_empty() {
        "sysadmin".to_string()
    } else {
        p.username
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(32)
            .collect()
    };
    let user = if user_clean.is_empty() { "sysadmin" } else { user_clean.as_str() };
    let tz = strip_controls_keep_space(if p.timezone.trim().is_empty() { "UTC" } else { p.timezone.trim() });

    let pass_opts = if p.password.is_empty() {
        String::new()
    } else {
        format!(" --iscrypted --password={}", shell_single_quote(&sha512_crypt(&p.password)))
    };

    let mut post_lines = Vec::new();
    if let Some(ssid) = p.wifi_ssid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let psk_part = match p.wifi_password.as_deref().filter(|s| !s.is_empty()) {
            Some(psk) => format!(" password {}", shell_single_quote(psk)),
            None => String::new(),
        };
        post_lines.push(format!(
            "nmcli dev wifi connect {}{} || true",
            shell_single_quote(ssid),
            psk_part
        ));
    }
    if p.run_post_install_ps1 {
        post_lines.push(
            r#"mkdir -p /tmp/bl
for p in /dev/sd*[0-9] /dev/nvme*p[0-9] /dev/mmcblk*p[0-9] /dev/vd*[0-9]; do
  [ -b "$p" ] || continue
  if mount "$p" /tmp/bl 2>/dev/null; then
    if [ -f /tmp/bl/BootLoom-Apps/setup.sh ]; then
      sh /tmp/bl/BootLoom-Apps/setup.sh
      umount /tmp/bl 2>/dev/null || true
      break
    fi
    umount /tmp/bl 2>/dev/null || true
  fi
done"#
                .to_string(),
        );
    }

    let post_cmd = if post_lines.is_empty() {
        String::new()
    } else {
        format!("\n%post\n{}\n%end\n", post_lines.join("\n"))
    };

    format!(
        r#"# BootLoom Kickstart
lang en_US.UTF-8
timezone {tz} --utc
network --hostname={host}
user --name={user} --groups=wheel{pass_opts}
autopart
clearpart --all --initlabel
reboot{post_cmd}
"#,
        tz = shell_single_quote(&tz),
        host = shell_single_quote(&host),
        user = shell_single_quote(user),
        pass_opts = pass_opts,
        post_cmd = post_cmd
    )
}

/// Write generated unattended script (`windows` / `ubuntu` / `kickstart`) to `/ventoy/` and optionally link to an ISO in `ventoy.json`.
pub fn write_unattended_to_usb(
    usb_root: &Path,
    kind: &str,
    content: &str,
    iso_rel_path: Option<&str>,
) -> Result<String, String> {
    let ventoy_dir = usb_root.join("ventoy");
    std::fs::create_dir_all(&ventoy_dir).map_err(|e| e.to_string())?;

    let filename = match kind {
        "windows" => "autounattend.xml",
        "ubuntu" => "user-data",
        "kickstart" | "fedora" | "rhel" => "ks.cfg",
        other => {
            return Err(format!(
                "Unknown unattended template kind '{other}' (expected windows, ubuntu, or kickstart)."
            ));
        }
    };
    let dest = ventoy_dir.join(filename);

    if let Some(iso) = iso_rel_path.map(str::trim).filter(|s| !s.is_empty()) {
        let iso_norm = if iso.starts_with('/') {
            iso.to_string()
        } else {
            format!("/{iso}")
        };
        let tmpl_norm = format!("/ventoy/{filename}");
        // Validate existing ventoy.json BEFORE overwriting the unattended script on disk
        let mut cfg = crate::config::BootLoomConfig::try_load_from_drive(usb_root)?;
        std::fs::write(&dest, content).map_err(|e| e.to_string())?;
        cfg.auto_install.retain(|e| e.image != iso_norm);
        cfg.auto_install.push(crate::config::AutoInstallEntry {
            image: iso_norm,
            template: vec![tmpl_norm],
        });
        cfg.save_to_drive(usb_root).map_err(|e| e.to_string())?;
    } else {
        std::fs::write(&dest, content).map_err(|e| e.to_string())?;
    }

    Ok(format!("Saved {filename} to {}", ventoy_dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha512_crypt_matches_openssl_vector() {
        let out = sha512_crypt_with_salt("testpass", "testsalt");
        assert_eq!(
            out,
            "$6$testsalt$zcc0po6c786cz9LdMIli0E4Zox6uXK6Khb536rxCF/JO..UDVYHeg9zCKnpkm0FyMFumVno4DCKiS8pQLicRP."
        );
    }

    #[test]
    fn test_autounattend_win11_bypasses_bitlocker_wifi_and_escaping() {
        let xml = generate_autounattend_xml(&UnattendedParams {
            username: "ad&min<1>".into(),
            password: "p@ss\"w<rd>&!".into(),
            hostname: "ws-01".into(),
            timezone: "UTC".into(),
            wifi_ssid: Some("CorpNet&5G".into()),
            wifi_password: Some("W!fi<Pass>".into()),
            win11_bypass_tpm_ram_sb: true,
            win11_bypass_nro: true,
            disable_bitlocker: true,
            disable_telemetry_bloat: true,
            run_post_install_ps1: true,
        });
        assert!(xml.contains("BypassTPMCheck"));
        assert!(xml.contains("BypassSecureBootCheck"));
        assert!(xml.contains("BypassRAMCheck"));
        assert!(xml.contains("BypassNRO"));
        assert!(xml.contains("PreventDeviceEncryption"));
        assert!(xml.contains("DisableWindowsConsumerFeatures"));
        assert!(xml.contains("AllowTelemetry"));
        assert!(xml.contains("BootLoom-Apps"));
        assert!(xml.contains("<ComputerName>ws-01</ComputerName>"));
        assert!(xml.contains("ad&amp;min&lt;1&gt;"));
        assert!(xml.contains("p@ss&quot;w&lt;rd&gt;&amp;!"));
        assert!(xml.contains("-EncodedCommand "));
    }

    #[test]
    fn test_ubuntu_and_kickstart_autoinstall_postinstall_hashed_and_escaped() {
        let params = UnattendedParams {
            username: "ops".into(),
            password: "pw\"with'chars".into(),
            hostname: "node01".into(),
            timezone: "Asia/Kolkata".into(),
            wifi_ssid: Some("Lab WiFi".into()),
            wifi_password: Some("secret'psk".into()),
            win11_bypass_tpm_ram_sb: false,
            win11_bypass_nro: false,
            disable_bitlocker: false,
            disable_telemetry_bloat: false,
            run_post_install_ps1: true,
        };
        let ubu = generate_ubuntu_autoinstall(&params);
        assert!(ubu.contains("#cloud-config"));
        assert!(ubu.contains("timezone: \"Asia/Kolkata\""));
        assert!(ubu.contains("password: \"$6$"));
        assert!(!ubu.contains("pw\"with'chars"));
        assert!(ubu.contains("\"Lab WiFi\""));
        assert!(ubu.contains("/BootLoom-Apps/setup.sh"));

        let ks = generate_kickstart_cfg(&params);
        assert!(ks.contains("network --hostname='node01'"));
        assert!(ks.contains("--iscrypted --password='$6$"));
        assert!(!ks.contains("pw\"with'chars"));
        assert!(ks.contains("nmcli dev wifi connect 'Lab WiFi' password 'secret'\\''psk'"));
        assert!(ks.contains("%post"));
        assert!(ks.contains("/BootLoom-Apps/setup.sh"));
    }
}
