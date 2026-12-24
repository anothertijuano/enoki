//! Saving the output into a folder the user picks with the Storage Access
//! Framework (`ACTION_OPEN_DOCUMENT_TREE`). The JNI lives behind
//! `cfg(target_os = "android")`; other platforms answer "not supported".

/// Opens the system directory picker and returns the chosen tree URI string,
/// whose write permission is persisted. Rejects with `cancelled` when the user
/// backs out.
#[cfg(target_os = "android")]
pub async fn pick_folder() -> Result<String, String> {
    use std::future::Future;
    use std::pin::Pin;

    use nsh::activity;
    use nsh::jni::{
        self,
        objects::{JObject, JValue},
    };

    const ACTION_OPEN_DOCUMENT_TREE: &str = "android.intent.action.OPEN_DOCUMENT_TREE";
    const READ_WRITE: i32 = 0x1 | 0x2;

    fn resolver<'local>(env: &mut jni::JNIEnv<'local>) -> jni::errors::Result<JObject<'local>> {
        let context = ndk_context::android_context();
        // SAFETY: NSH sets this once, before any module code runs, and it lives
        // for the process.
        let context: JObject<'local> = unsafe { JObject::from_raw(context.context().cast()) };
        env.call_method(&context, "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()
    }

    let started = nsh::with_env(|env| {
        let action = env.new_string(ACTION_OPEN_DOCUMENT_TREE)?;
        let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
        let started: Pin<Box<dyn Future<Output = Result<activity::ActivityResult, activity::ActivityError>> + Send>> =
            Box::pin(activity::start_for_result(env, &intent));
        Ok(started)
    })
    .map_err(|e| e.to_string())?;

    let result = started.await.map_err(|e| e.to_string())?;
    if result.code != activity::RESULT_OK {
        return Err("cancelled".to_owned());
    }
    let data = result.data.ok_or("no folder was returned")?;

    nsh::with_env(|env| {
        let uri = env.call_method(data.as_obj(), "getData", "()Landroid/net/Uri;", &[])?.l()?;
        let resolver = resolver(env)?;
        env.call_method(
            &resolver,
            "takePersistableUriPermission",
            "(Landroid/net/Uri;I)V",
            &[JValue::Object(&uri), JValue::Int(READ_WRITE)],
        )?;
        let s = env.call_method(&uri, "toString", "()Ljava/lang/String;", &[])?.l()?;
        let s: jni::objects::JString = s.into();
        Ok(String::from(env.get_string(&s)?))
    })
    .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
pub async fn pick_folder() -> Result<String, String> {
    Err("choosing a folder is not supported on this platform".to_owned())
}

/// Writes `files` (name → bytes) into a new subdirectory of the tree URI.
#[cfg(target_os = "android")]
pub fn save_to_tree(tree_uri: &str, dir_name: &str, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    use nsh::jni::{
        self,
        objects::{JObject, JValue},
    };

    const MIME_DIR: &str = "vnd.android.document/directory";
    const MIME_FILE: &str = "application/octet-stream";

    fn resolver<'local>(env: &mut jni::JNIEnv<'local>) -> jni::errors::Result<JObject<'local>> {
        let context = ndk_context::android_context();
        let context: JObject<'local> = unsafe { JObject::from_raw(context.context().cast()) };
        env.call_method(&context, "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()
    }

    nsh::with_env(|env| {
        let resolver = resolver(env)?;
        let uri = env.new_string(tree_uri)?;
        let tree = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&uri)],
            )?
            .l()?;

        let mime_dir = env.new_string(MIME_DIR)?;
        let name = env.new_string(dir_name)?;
        // `createDocument` wants a document Uri, not the tree Uri.
        let document_id = env
            .call_static_method(
                "android/provider/DocumentsContract",
                "getTreeDocumentId",
                "(Landroid/net/Uri;)Ljava/lang/String;",
                &[JValue::Object(&tree)],
            )?
            .l()?;
        let document_uri = env
            .call_static_method(
                "android/provider/DocumentsContract",
                "buildDocumentUriUsingTree",
                "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&tree), JValue::Object(&document_id)],
            )?
            .l()?;
        let dir = env
            .call_static_method(
                "android/provider/DocumentsContract",
                "createDocument",
                "(Landroid/content/ContentResolver;Landroid/net/Uri;Ljava/lang/String;Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&resolver), JValue::Object(&document_uri), JValue::Object(&mime_dir), JValue::Object(&name)],
            )?
            .l()?;

        for (file_name, bytes) in files {
            let mime = env.new_string(MIME_FILE)?;
            let name = env.new_string(file_name)?;
            let file_uri = env
                .call_static_method(
                    "android/provider/DocumentsContract",
                    "createDocument",
                    "(Landroid/content/ContentResolver;Landroid/net/Uri;Ljava/lang/String;Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(&resolver), JValue::Object(&dir), JValue::Object(&mime), JValue::Object(&name)],
                )?
                .l()?;
            let mode = env.new_string("w")?;
            let stream = env
                .call_method(
                    &resolver,
                    "openOutputStream",
                    "(Landroid/net/Uri;Ljava/lang/String;)Ljava/io/OutputStream;",
                    &[JValue::Object(&file_uri), JValue::Object(&mode)],
                )?
                .l()?;
            for chunk in bytes.chunks(32 * 1024) {
                let array = env.byte_array_from_slice(chunk)?;
                let array: JObject = array.into();
                env.call_method(&stream, "write", "([B)V", &[JValue::Object(&array)])?;
            }
            env.call_method(&stream, "close", "()V", &[])?;
        }
        Ok(())
    })
    .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
pub fn save_to_tree(_tree_uri: &str, _dir_name: &str, _files: &[(String, Vec<u8>)]) -> Result<(), String> {
    Err("saving to a folder is not supported on this platform".to_owned())
}
