use crate::capabilities::is_shipped_mod_verified;
use crate::host_bridge::{ModActionRequest, ModVmServices, OrbisHostSnapshot};
use crate::io_backend::AsyncIoBackend;
use crate::runtime::ModMountSpec;
use crate::spec::{UiNodeKind, UiNodeSpec};
use crate::vm_instance::ModVmInstance;
use orbis_deck::{OrbisHome, SharedStore, UserSettings, load_mod_manifest, valid_slug};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct MountEnv<'a> {
    pub home: &'a OrbisHome,
    pub io: Option<&'a AsyncIoBackend>,
    pub settings: &'a UserSettings,
}

pub(crate) struct MountedMod {
    pub mod_name: String,
    pub props: Value,
    pub vm: Option<ModVmInstance>,
    pub last_good_tree: UiNodeSpec,
    pub error: Option<String>,
}

pub(crate) fn sync_mounts_impl(
    env: MountEnv<'_>,
    mounts: &mut BTreeMap<String, MountedMod>,
    queued: &mut Vec<ModActionRequest>,
    specs: &[ModMountSpec],
    snap: &OrbisHostSnapshot,
) {
    let wanted: BTreeSet<&str> = specs.iter().map(|m| m.mount_key.as_str()).collect();
    let removed: Vec<String> = mounts
        .keys()
        .filter(|k| !wanted.contains(k.as_str()))
        .cloned()
        .collect();
    for key in removed {
        if let Some(entry) = mounts.remove(&key) {
            shutdown_entry(entry, queued);
        }
    }

    let (mut ok_mods, mut err_mods) = (BTreeSet::new(), BTreeSet::new());
    for spec in specs {
        if mounts
            .get(&spec.mount_key)
            .is_some_and(|e| e.mod_name == spec.mod_name && e.props == spec.props)
        {
            continue;
        }
        if let Some(old) = mounts.remove(&spec.mount_key) {
            shutdown_entry(old, queued);
        }
        let entry = match mount_fresh_vm(&env, &spec.mod_name, &spec.props, snap) {
            Ok((vm, tree)) => {
                ok_mods.insert(spec.mod_name.clone());
                MountedMod {
                    mod_name: spec.mod_name.clone(),
                    props: spec.props.clone(),
                    vm: Some(vm),
                    last_good_tree: tree,
                    error: None,
                }
            }
            Err(err) => {
                err_mods.insert(spec.mod_name.clone());
                write_mod_error(env.home, &spec.mod_name, &err);
                MountedMod {
                    mod_name: spec.mod_name.clone(),
                    props: spec.props.clone(),
                    vm: None,
                    last_good_tree: UiNodeSpec::error_card(
                        format!("Mod Error ({})", spec.mod_name),
                        &err,
                    ),
                    error: Some(err),
                }
            }
        };
        mounts.insert(spec.mount_key.clone(), entry);
    }

    for name in ok_mods.difference(&err_mods) {
        clear_mod_error(env.home, name);
    }
}

pub(crate) fn reload_mod_impl(
    env: MountEnv<'_>,
    mounts: &mut BTreeMap<String, MountedMod>,
    queued: &mut Vec<ModActionRequest>,
    mod_name: &str,
    snap: &OrbisHostSnapshot,
) -> Result<(), String> {
    let keys: Vec<String> = mounts
        .iter()
        .filter(|(_, e)| e.mod_name == mod_name)
        .map(|(k, _)| k.clone())
        .collect();
    if keys.is_empty() {
        return Ok(());
    }

    let mut prepared = Vec::with_capacity(keys.len());
    for key in &keys {
        let props = &mounts[key].props;
        match mount_fresh_vm(&env, mod_name, props, snap) {
            Ok((vm, tree)) => prepared.push((key.clone(), vm, tree)),
            Err(err) => {
                for (_, mut staged, _) in prepared {
                    staged.shutdown();
                }
                write_mod_error(env.home, mod_name, &err);
                return Err(err);
            }
        }
    }

    for (key, new_vm, new_tree) in prepared {
        if let Some(entry) = mounts.get_mut(&key) {
            if let Some(mut old_vm) = entry.vm.take() {
                old_vm.shutdown();
                queued.extend(old_vm.drain_actions());
            }
            entry.vm = Some(new_vm);
            entry.last_good_tree = new_tree;
            entry.error = None;
        }
    }
    clear_mod_error(env.home, mod_name);
    Ok(())
}

fn mount_fresh_vm(
    env: &MountEnv<'_>,
    mod_name: &str,
    props: &Value,
    snap: &OrbisHostSnapshot,
) -> Result<(ModVmInstance, UiNodeSpec), String> {
    if !valid_slug(mod_name) {
        return Err(format!("invalid mod slug {mod_name:?}"));
    }
    let mod_dir = env.home.paths().mods.join(mod_name);
    let mut manifest = load_mod_manifest(&mod_dir).map_err(|e| format!("{e:#}"))?;
    // Bind runtime identity to the mounted directory slug to prevent manifest spoofing.
    manifest.name = mod_name.to_string();
    let services = ModVmServices {
        home: Some(env.home.clone()),
        io: env.io.cloned(),
        settings: env.settings.clone(),
        shipped_verified: is_shipped_mod_verified(env.home, mod_name),
    };
    let mut vm = ModVmInstance::mount_with_services(
        &mod_dir,
        manifest,
        props.clone(),
        false,
        snap,
        services,
    );
    if vm.is_tripped() {
        let msg = vm.error_message().unwrap_or("mod init failed").to_string();
        vm.shutdown();
        return Err(msg);
    }
    let tree = vm.render_if_dirty(snap).clone();
    if vm.is_tripped() || matches!(tree.kind, UiNodeKind::ErrorCard { .. }) {
        let msg = vm
            .error_message()
            .map(str::to_string)
            .unwrap_or_else(|| match &tree.kind {
                UiNodeKind::ErrorCard { detail, .. } => detail.clone(),
                _ => "mod render failed".into(),
            });
        vm.shutdown();
        return Err(msg);
    }
    Ok((vm, tree))
}

pub(crate) fn shutdown_entry(mut entry: MountedMod, queued: &mut Vec<ModActionRequest>) {
    if let Some(mut vm) = entry.vm.take() {
        vm.shutdown();
        queued.extend(vm.drain_actions());
    }
}

pub(crate) fn step_all_vms(
    home: &OrbisHome,
    mounts: &mut BTreeMap<String, MountedMod>,
    mut step: impl FnMut(&mut ModVmInstance) -> Vec<ModActionRequest>,
) -> Vec<ModActionRequest> {
    let mut out = Vec::new();
    for entry in mounts.values_mut() {
        if let Some(ref mut vm) = entry.vm {
            let was_tripped = vm.is_tripped();
            out.extend(step(vm));
            record_runtime_trip(home, entry, was_tripped);
        }
    }
    out
}

pub(crate) fn record_runtime_trip(home: &OrbisHome, entry: &mut MountedMod, was_tripped: bool) {
    if !was_tripped
        && let Some(ref vm) = entry.vm
        && vm.is_tripped()
    {
        let msg = vm
            .error_message()
            .unwrap_or("mod runtime error")
            .to_string();
        write_mod_error(home, &entry.mod_name, &msg);
        entry.last_good_tree = vm.current_tree().clone();
        entry.error = Some(msg);
    }
}

pub(crate) fn persist_shared_actions(
    shared_store: Option<&mut SharedStore>,
    actions: Vec<ModActionRequest>,
) -> Vec<ModActionRequest> {
    if let Some(store) = shared_store {
        for act in &actions {
            if let ModActionRequest::SetShared { key, value } = act {
                let _ = store.set_and_save(key.clone(), value.clone());
            }
        }
    }
    actions
}

fn write_mod_error(home: &OrbisHome, mod_name: &str, msg: &str) {
    if valid_slug(mod_name) {
        home.write_error_file(&format!("mods/{mod_name}"), msg);
    }
}

fn clear_mod_error(home: &OrbisHome, mod_name: &str) {
    if valid_slug(mod_name) {
        home.clear_error_file(&format!("mods/{mod_name}"));
    }
}
