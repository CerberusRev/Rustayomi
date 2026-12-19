use serde::{de::DeserializeOwned, Serialize};
use tauri::{plugin::TauriPlugin, Manager, Runtime};

pub struct ExtensionHost<R: Runtime> {
    #[cfg(target_os = "android")]
    handle: tauri::plugin::PluginHandle<R>,
    #[cfg(not(target_os = "android"))]
    runtime: std::marker::PhantomData<R>,
}

impl<R: Runtime> ExtensionHost<R> {
    pub async fn call<T: DeserializeOwned>(
        &self,
        command: &str,
        args: impl Serialize,
    ) -> Result<T, String> {
        #[cfg(target_os = "android")]
        {
            self.handle.run_mobile_plugin_async(command, args).await.map_err(|error| error.to_string())
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (command, args);
            Err("The extension host requires Android.".into())
        }
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("extension-host")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            app.manage(ExtensionHost {
                handle: api.register_android_plugin("com.tetsuyomi.extensions", "ExtensionPlugin")?,
            });
            #[cfg(not(target_os = "android"))]
            {
                let _ = api;
                app.manage(ExtensionHost::<R> { runtime: std::marker::PhantomData });
            }
            Ok(())
        })
        .build()
}
