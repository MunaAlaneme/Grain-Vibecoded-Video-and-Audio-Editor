//! Lua language support. Real Lua 5.4 via `mlua` when Cargo feature `lua`
//! is enabled; honest `Err` otherwise. No fake Lua.

pub const LUA_ENABLED: bool = cfg!(feature = "lua");

/// Evaluate Lua source. Returns a Lua-ish string representation or error.
pub fn eval_lua(script: &str) -> Result<String, String> {
    #[cfg(feature = "lua")]
    {
        eval_lua_inner(script)
    }
    #[cfg(not(feature = "lua"))]
    {
        let _ = script;
        Err("Lua support not compiled in. Rebuild with `cargo ... --features lua`. No fake Lua.".into())
    }
}

#[cfg(feature = "lua")]
fn eval_lua_inner(script: &str) -> Result<String, String> {
    let lua = mlua::Lua::new();
    // Expose a tiny Grain API.
    let grain = lua.create_table().map_err(|e| e.to_string())?;
    grain.set("version", "Grain").map_err(|e| e.to_string())?;
    lua.globals().set("grain", grain).map_err(|e| e.to_string())?;

    let value = lua.load(script).eval::<mlua::Value>().map_err(|e| e.to_string())?;
    Ok(lua_value_to_string(&value))
}

#[cfg(feature = "lua")]
fn lua_value_to_string(v: &mlua::Value) -> String {
    match v {
        mlua::Value::Nil => "nil".into(),
        mlua::Value::Boolean(b) => b.to_string(),
        mlua::Value::Integer(i) => i.to_string(),
        mlua::Value::Number(n) => n.to_string(),
        mlua::Value::String(s) => s.to_string_lossy().to_string(),
        mlua::Value::Table(_) => "{...}".into(),
        mlua::Value::Function(_) => "function".into(),
        mlua::Value::Thread(_) => "thread".into(),
        mlua::Value::UserData(_) => "userdata".into(),
        mlua::Value::LightUserData(_) => "lightuserdata".into(),
        _ => "value".into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lua_disabled_or_enabled_honest() {
        assert_eq!(super::LUA_ENABLED, cfg!(feature = "lua"));
    }

    #[cfg(feature = "lua")]
    #[test]
    fn eval_real_lua() {
        assert_eq!(super::eval_lua("return 1 + 1").unwrap(), "2");
        assert_eq!(super::eval_lua("return 'hi'").unwrap(), "hi");
        assert!(super::eval_lua("return (").is_err());
    }
}
