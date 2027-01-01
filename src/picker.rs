use windows::Win32::{System::Com::*, UI::Shell::*};
pub fn choose() -> crate::Res<Option<std::path::PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
        )?;
        dialog.SetTitle(windows::core::w!(
            "録画フォルダーを選択 / Select your recording folder"
        ))?;
        if dialog.Show(None).is_err() {
            return Ok(None);
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.as_ptr().cast()));
        Ok(Some(text?.into()))
    }
}
