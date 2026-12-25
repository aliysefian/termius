//! Container and service counts from a host. The script counts **on the host** and prints numbers only, so no container,
//! image or unit name ever reaches this computer.

use sshvault_intel::rules::Counts;

pub const SCRIPT: &str = r#"export LC_ALL=C
t=''; command -v timeout >/dev/null 2>&1 && t='timeout 8'
for r in docker podman; do
  command -v $r >/dev/null 2>&1 || continue
  # A `docker` that is really podman would count every container twice.
  if [ $r = docker ] && command -v podman >/dev/null 2>&1 && docker --version 2>/dev/null | grep -qi podman; then continue; fi
  if out=$($t $r ps -a --format '{{.State}}|{{.Status}}' 2>/dev/null); then
    printf '%s\n' "$out" | awk -F'|' 'NF>1{n++; if($1=="running")u++; if($1=="restarting")s++; if($2 ~ /\(unhealthy\)/)h++} END{printf "containers %d %d %d %d\n",n,u,h,s}'
  else
    echo "containers unreadable"
  fi
done
if command -v systemctl >/dev/null 2>&1; then
  if out=$($t systemctl list-units --type=service --all --no-legend --plain --no-pager 2>/dev/null); then
    printf '%s\n' "$out" | awk 'NF>=4{n++; if($4=="running")u++; if($3=="failed")f++; if($4=="auto-restart")s++} END{printf "services %d %d %d %d\n",n,u,f,s}'
  else
    echo "services unreadable"
  fi
fi
echo end
"#;

#[derive(Debug, Default, PartialEq)]
pub struct Workloads {
    /// Docker and Podman together. `None`: neither is there, or one could not be read (a partial total would mislead).
    pub containers: Option<Counts>,
    pub services: Option<Counts>,
    /// For the person: what was installed but could not be read.
    pub unreadable: Vec<&'static str>,
}

/// Only the exact shapes the script prints are accepted; anything else a host sends is ignored.
pub fn parse(out: &str) -> Workloads {
    let mut w = Workloads::default();
    let mut containers: Option<Counts> = None;
    for line in out.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let (kind, rest) = match parts.split_first() {
            Some((k @ (&"containers" | &"services"), rest)) => (*k, rest),
            _ => continue,
        };
        if rest == ["unreadable"] {
            w.unreadable.push(if kind == "containers" { "containers" } else { "services" });
            continue;
        }
        let Ok(n) = rest.iter().map(|s| s.parse::<u32>()).collect::<Result<Vec<_>, _>>() else { continue };
        let [total, running, failing, restarting] = n[..] else { continue };
        let c = Counts { total, running, failing, restarting };
        if kind == "containers" {
            let sum = containers.unwrap_or_default();
            containers = Some(Counts {
                total: sum.total.saturating_add(c.total),
                running: sum.running.saturating_add(c.running),
                failing: sum.failing.saturating_add(c.failing),
                restarting: sum.restarting.saturating_add(c.restarting),
            });
        } else {
            w.services = Some(c);
        }
    }
    if !w.unreadable.contains(&"containers") {
        w.containers = containers;
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_counts_are_read() {
        let w = parse("containers 3 2 1 0\ncontainers 1 1 0 0\nservices 90 40 2 1\nend\n");
        assert_eq!(w.containers, Some(Counts { total: 4, running: 3, failing: 1, restarting: 0 }));
        assert_eq!(w.services, Some(Counts { total: 90, running: 40, failing: 2, restarting: 1 }));
        let w = parse("containers 3 2 1 0\ncontainers unreadable\nservices x y z w\nweb-1 is down\n");
        assert_eq!((w.containers, w.services, w.unreadable), (None, None, vec!["containers"]));
    }

    /// The script run by a real shell against stand-in `docker` and `systemctl` programs that print names.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_script_counts_on_the_host_and_prints_no_names() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let stub = |name: &str, body: &str| {
            let p = dir.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        stub("docker", "printf 'running|Up 2 hours (healthy)\\nrunning|Up 1 hour (unhealthy)\\nrestarting|Restarting (1) 3 seconds ago\\nexited|Exited (0)\\n'");
        stub("systemctl", "printf 'canary-a.service loaded active running A\\ncanary-b.service loaded failed failed B\\ncanary-c.service loaded activating auto-restart C\\n'");
        // Only the stubs and the tools the script needs, so a real podman on this machine is not counted.
        for tool in ["sh", "awk", "grep", "timeout"] {
            let real = ["/usr/bin", "/bin"].iter().map(|d| std::path::Path::new(d).join(tool)).find(|p| p.exists()).expect(tool);
            std::os::unix::fs::symlink(real, dir.path().join(tool)).unwrap();
        }
        let out = std::process::Command::new("/bin/sh").arg("-c").arg(SCRIPT).env("PATH", dir.path()).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(!text.contains("canary"), "{text}");
        let w = parse(&text);
        assert_eq!(w.containers, Some(Counts { total: 4, running: 2, failing: 1, restarting: 1 }), "{text}");
        assert_eq!(w.services, Some(Counts { total: 3, running: 1, failing: 1, restarting: 1 }), "{text}");
    }
}
