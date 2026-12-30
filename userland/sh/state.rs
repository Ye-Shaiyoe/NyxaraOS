//! Fixed-capacity environment and alias tables for `/bin/nsh`.
//! Stored in `.bss` so Ring 3 stack usage stays tiny.

pub const MAX_ENV: usize = 32;
pub const MAX_KEY: usize = 32;
pub const MAX_VAL: usize = 128;

pub const MAX_ALIASES: usize = 24;
pub const MAX_ALIAS_NAME: usize = 32;
pub const MAX_ALIAS_VAL: usize = 128;

#[derive(Copy, Clone)]
struct KvEntry<const K: usize, const V: usize> {
    used: bool,
    key_len: usize,
    val_len: usize,
    key: [u8; K],
    val: [u8; V],
}

impl<const K: usize, const V: usize> KvEntry<K, V> {
    const fn empty() -> Self {
        Self {
            used: false,
            key_len: 0,
            val_len: 0,
            key: [0; K],
            val: [0; V],
        }
    }

    fn key_str(&self) -> &str {
        core::str::from_utf8(&self.key[..self.key_len]).unwrap_or("")
    }

    fn val_str(&self) -> &str {
        core::str::from_utf8(&self.val[..self.val_len]).unwrap_or("")
    }

    fn set(&mut self, k: &str, v: &str) {
        let kb = k.as_bytes();
        let vb = v.as_bytes();
        self.key_len = kb.len().min(K);
        self.val_len = vb.len().min(V);
        self.key[..self.key_len].copy_from_slice(&kb[..self.key_len]);
        self.val[..self.val_len].copy_from_slice(&vb[..self.val_len]);
        self.used = true;
    }
}

pub struct ShellEnv {
    env: [KvEntry<MAX_KEY, MAX_VAL>; MAX_ENV],
    aliases: [KvEntry<MAX_ALIAS_NAME, MAX_ALIAS_VAL>; MAX_ALIASES],
    pub last_status: i32,
}

impl ShellEnv {
    pub const fn new() -> Self {
        Self {
            env: [KvEntry::empty(); MAX_ENV],
            aliases: [KvEntry::empty(); MAX_ALIASES],
            last_status: 0,
        }
    }

    pub fn init_defaults(&mut self) {
        self.set_env("PATH", "/bin");
        self.set_env("HOME", "/");
        self.set_env("USER", "nyxara");
        self.set_env("HOSTNAME", "NyxaraOS");
        self.set_env("SHELL", "/bin/nsh");
        self.set_env("PWD", "/");
    }

    pub fn get_env(&self, key: &str) -> Option<&str> {
        for e in &self.env {
            if e.used && e.key_str() == key {
                return Some(e.val_str());
            }
        }
        None
    }

    pub fn set_env(&mut self, key: &str, val: &str) -> bool {
        if key.is_empty() || key.len() > MAX_KEY {
            return false;
        }
        for e in &mut self.env {
            if e.used && e.key_str() == key {
                e.set(key, val);
                return true;
            }
        }
        for e in &mut self.env {
            if !e.used {
                e.set(key, val);
                return true;
            }
        }
        false
    }

    pub fn unset_env(&mut self, key: &str) -> bool {
        for e in &mut self.env {
            if e.used && e.key_str() == key {
                e.used = false;
                return true;
            }
        }
        false
    }

    pub fn for_each_env(&self, mut f: impl FnMut(&str, &str)) {
        for e in &self.env {
            if e.used {
                f(e.key_str(), e.val_str());
            }
        }
    }

    pub fn get_alias(&self, name: &str) -> Option<&str> {
        for a in &self.aliases {
            if a.used && a.key_str() == name {
                return Some(a.val_str());
            }
        }
        None
    }

    pub fn set_alias(&mut self, name: &str, val: &str) -> bool {
        if name.is_empty() || name.len() > MAX_ALIAS_NAME {
            return false;
        }
        for a in &mut self.aliases {
            if a.used && a.key_str() == name {
                a.set(name, val);
                return true;
            }
        }
        for a in &mut self.aliases {
            if !a.used {
                a.set(name, val);
                return true;
            }
        }
        false
    }

    pub fn unset_alias(&mut self, name: &str) -> bool {
        for a in &mut self.aliases {
            if a.used && a.key_str() == name {
                a.used = false;
                return true;
            }
        }
        false
    }

    pub fn clear_aliases(&mut self) {
        for a in &mut self.aliases {
            a.used = false;
        }
    }

    pub fn for_each_alias(&self, mut f: impl FnMut(&str, &str)) {
        for a in &self.aliases {
            if a.used {
                f(a.key_str(), a.val_str());
            }
        }
    }

    /// Build a null-terminated `KEY=VALUE\0...` buffer and pointer array for `execve`.
    pub fn build_envp<'a>(
        &self,
        arena: &'a mut [u8],
        ptrs: &'a mut [*const u8; MAX_ENV + 1],
    ) -> usize {
        let mut off = 0usize;
        let mut count = 0usize;
        for e in &self.env {
            if !e.used || count >= MAX_ENV {
                continue;
            }
            let kb = &e.key[..e.key_len];
            let vb = &e.val[..e.val_len];
            let need = kb.len() + 1 + vb.len() + 1;
            if off + need > arena.len() {
                break;
            }
            let start = off;
            arena[off..off + kb.len()].copy_from_slice(kb);
            off += kb.len();
            arena[off] = b'=';
            off += 1;
            arena[off..off + vb.len()].copy_from_slice(vb);
            off += vb.len();
            arena[off] = 0;
            off += 1;
            ptrs[count] = arena[start..].as_ptr();
            count += 1;
        }
        ptrs[count] = core::ptr::null();
        count
    }
}

pub fn is_valid_var_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}
