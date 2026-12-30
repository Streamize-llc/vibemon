//! One bounded input per invocation. Silence and exit 0 on all error paths.
//! The CLI must never mistake a diagnostic for a permission decision.
use crew_platform::{self as plat, Map, Packet};
use std::{
    io::{self, Read},
    path::Path,
};
pub fn deliver(root: &Path, tool: crew_core::Provider, source: impl Read) -> io::Result<()> {
    let map = Map::read(root)?;
    if map.grants.is_empty() {
        return Ok(());
    }
    let mut bytes = Vec::new();
    const MAX: u64 = 1024 * 1024;
    source.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Ok(());
    }
    let raw: serde_json::Value = serde_json::from_slice(&bytes)?;
    let cwd = raw["cwd"].as_str().ok_or_else(plat::invalid)?;
    let grant = map.grant(Path::new(cwd), tool)?;
    let now = jiff::Timestamp::now().as_millisecond();
    let mut signal =
        crew_core::from_hook(&grant.project, tool, &raw, now).map_err(|_| plat::invalid())?;
    if !grant.usage {
        signal.usage = None
    }
    let p = Packet {
        epoch: map.epoch.clone(),
        signal,
    };
    if !map.allows(&p, now) {
        return Ok(());
    }
    if plat::send(root, &p).is_err() {
        plat::queue::push(root, &p)?
    }
    Ok(())
}
