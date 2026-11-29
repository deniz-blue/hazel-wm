pub trait LuaTypeDef {
    fn name() -> &'static str;
    fn dump();
}

#[macro_export]
macro_rules! lua_typedef {
    (
        $class:ident => $impl_into:ty {
            $( extends $parent:literal ; )?
            $( extern $global:ident ; )*
            $( fn( $($staticparam:ident : $staticparam_tt:tt),* $(,)? ) -> $staticret:ty ; )*
            $( let $field:ident : $field_ty:ty ; )*
            $( use $name:ident => $type:ty ; )*
            $( event $event:ident ( $($event_param:ident : $event_param_ty:ty),* $(,)? ) ; )*
            $( fn $method:ident ( $($param:ident : $param_tt:ty),* $(,)? ) -> $ret:ty ; )*
        }
    ) => {
        impl $crate::lua::typedefs::LuaTypeDef for $impl_into {
            fn name() -> &'static str {
                stringify!($class)
            }

            fn dump() {
                print!("--- @class {}", stringify!($class));
                $( print!(" : {}", $parent); )?
                println!();
                $(
                    println!("--- @field {} {}", stringify!($field), stringify!($field_ty));
                )*

                // Static constructors → @overload (compatible with methods)
                $(
                    print!("--- @overload fun(");
                    let mut __first = true;
                    $(
                        if !__first { print!(", "); }
                        print!("{}: {}", stringify!($staticparam), stringify!($staticparam_tt));
                        __first = false;
                    )*
                    println!("): {}", stringify!($staticret));
                )*

                println!("local {} = {{}}\n", stringify!($class));

                $(
                    println!("{} = {}", stringify!($global), stringify!($class));
                )*

                $(
                    println!("--- @class {}", stringify!($class));
                    $(
                        println!("--- @param {} {}", stringify!($param), stringify!($param_tt));
                    )*
                    let returned = stringify!($ret);
                    println!("--- @return {}", returned.strip_prefix('(').and_then(|inner| inner.strip_suffix(')')).unwrap_or(returned));
                    print!("function {}:{}(", stringify!($class), stringify!($method));

                    let mut _first = true;
                    $(
                        if !_first { print!(", "); }
                        print!("{}", stringify!($param));
                        _first = false;
                    )*
                    println!(") end\n");
                )*

                $(
                    println!("--- @param event \"{}\"", stringify!($name));
                    println!("--- @param callback fun(e: {})", stringify!($type));
                    println!("--- @return fun() unlisten");
                    println!("function {}:on(event, callback) end\n", stringify!($class));
                )*

                $(
                    println!("--- @param event \"{}\"", stringify!($event));
                    print!("--- @param callback fun(");
                    let mut __first = true;
                    $(
                        if !__first { print!(", "); }
                        print!("{}: {}", stringify!($event_param), stringify!($event_param_ty));
                        __first = false;
                    )*
                    println!(")");
                    println!("--- @return fun() unlisten");
                    println!("function {}:on(event, callback) end\n", stringify!($class));
                )*
            }
        }
    };
}
