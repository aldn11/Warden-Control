use std::path::PathBuf;

use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::providers::sftp::{
    join_remote_path, SftpDirListing, SftpSessionStatus, SftpTransferDirection,
    SftpTransferProgress, MAX_QUICK_EDIT_BYTES, SFTP_TRANSFER_PROGRESS_EVENT,
};
use crate::SessionManagerState;

#[tauri::command]
pub fn sftp_status(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
) -> AppResult<SftpSessionStatus> {
    sessions.0.get_sftp_status(&session_id)
}

#[tauri::command]
pub async fn sftp_list_dir(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    path: Option<String>,
    update_cwd: Option<bool>,
) -> AppResult<SftpDirListing> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    let listing = client.list_dir(path.as_deref()).await?;
    if update_cwd.unwrap_or(false) {
        sessions
            .0
            .update_session_cwd(&session_id, listing.path.clone());
    }
    Ok(listing)
}

#[tauri::command]
pub async fn sftp_read_file(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    path: String,
) -> AppResult<String> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    client.read_file_text(&path, MAX_QUICK_EDIT_BYTES).await
}

#[tauri::command]
pub async fn sftp_write_file(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    path: String,
    content: String,
) -> AppResult<()> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    client.write_file_text(&path, &content).await
}

#[tauri::command]
pub async fn sftp_upload_bytes(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    remote_dir: String,
    file_name: String,
    bytes: Vec<u8>,
    transfer_id: Option<String>,
) -> AppResult<String> {
    let trimmed_name = file_name.trim();
    if trimmed_name.is_empty()
        || trimmed_name.contains('/')
        || trimmed_name == "."
        || trimmed_name == ".."
    {
        return Err(AppError::Validation(
            "Invalid file name for SFTP upload".to_string(),
        ));
    }
    let client = sessions.0.get_sftp_client(&session_id)?;
    let remote_path = join_remote_path(&remote_dir, trimmed_name);
    let transfer_id = transfer_id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let total_bytes = bytes.len() as u64;
    let cancel_flag = sessions.0.register_transfer(&transfer_id, &session_id);

    let result = client
        .upload_bytes(
            &remote_path,
            &bytes,
            Some(&cancel_flag),
            |transferred, total| {
                let _ = app.emit(
                    SFTP_TRANSFER_PROGRESS_EVENT,
                    SftpTransferProgress {
                        transfer_id: transfer_id.clone(),
                        session_id: session_id.clone(),
                        direction: SftpTransferDirection::Upload,
                        file_name: trimmed_name.to_string(),
                        remote_path: remote_path.clone(),
                        bytes_transferred: transferred,
                        total_bytes: total,
                        done: false,
                        error: None,
                    },
                );
            },
        )
        .await;

    sessions.0.finish_transfer(&transfer_id);

    let _ = app.emit(
        SFTP_TRANSFER_PROGRESS_EVENT,
        SftpTransferProgress {
            transfer_id,
            session_id,
            direction: SftpTransferDirection::Upload,
            file_name: trimmed_name.to_string(),
            remote_path: remote_path.clone(),
            bytes_transferred: if result.is_ok() { total_bytes } else { 0 },
            total_bytes,
            done: true,
            error: result.as_ref().err().map(ToString::to_string),
        },
    );

    result?;
    Ok(remote_path)
}

#[tauri::command]
pub async fn sftp_upload_local_file(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    local_path: String,
    remote_dir: String,
    transfer_id: Option<String>,
) -> AppResult<String> {
    let local = PathBuf::from(&local_path);
    let file_name = local
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::Validation("Invalid local file path".to_string()))?
        .to_string();

    let client = sessions.0.get_sftp_client(&session_id)?;
    let remote_path = join_remote_path(&remote_dir, &file_name);
    let transfer_id = transfer_id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut last_total = 0u64;
    let cancel_flag = sessions.0.register_transfer(&transfer_id, &session_id);

    let result = client
        .upload_local_file(
            &local,
            &remote_path,
            Some(&cancel_flag),
            |transferred, total| {
                last_total = total;
                let _ = app.emit(
                    SFTP_TRANSFER_PROGRESS_EVENT,
                    SftpTransferProgress {
                        transfer_id: transfer_id.clone(),
                        session_id: session_id.clone(),
                        direction: SftpTransferDirection::Upload,
                        file_name: file_name.clone(),
                        remote_path: remote_path.clone(),
                        bytes_transferred: transferred,
                        total_bytes: total,
                        done: false,
                        error: None,
                    },
                );
            },
        )
        .await;

    sessions.0.finish_transfer(&transfer_id);

    let _ = app.emit(
        SFTP_TRANSFER_PROGRESS_EVENT,
        SftpTransferProgress {
            transfer_id,
            session_id,
            direction: SftpTransferDirection::Upload,
            file_name,
            remote_path: remote_path.clone(),
            bytes_transferred: if result.is_ok() { last_total } else { 0 },
            total_bytes: last_total,
            done: true,
            error: result.as_ref().err().map(ToString::to_string),
        },
    );

    result?;
    Ok(remote_path)
}

#[tauri::command]
pub async fn sftp_download_file(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    remote_path: String,
    local_path: Option<String>,
    transfer_id: Option<String>,
) -> AppResult<String> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    let file_name = remote_path
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("download")
        .to_string();

    let dest = match local_path {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => {
            let base = dirs::download_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| PathBuf::from("."));
            base.join(&file_name)
        }
    };

    let transfer_id = transfer_id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut last_total = 0u64;
    let cancel_flag = sessions.0.register_transfer(&transfer_id, &session_id);

    let result = client
        .download_to_local_file(
            &remote_path,
            &dest,
            Some(&cancel_flag),
            |transferred, total| {
                last_total = total;
                let _ = app.emit(
                    SFTP_TRANSFER_PROGRESS_EVENT,
                    SftpTransferProgress {
                        transfer_id: transfer_id.clone(),
                        session_id: session_id.clone(),
                        direction: SftpTransferDirection::Download,
                        file_name: file_name.clone(),
                        remote_path: remote_path.clone(),
                        bytes_transferred: transferred,
                        total_bytes: total,
                        done: false,
                        error: None,
                    },
                );
            },
        )
        .await;

    sessions.0.finish_transfer(&transfer_id);

    let _ = app.emit(
        SFTP_TRANSFER_PROGRESS_EVENT,
        SftpTransferProgress {
            transfer_id,
            session_id,
            direction: SftpTransferDirection::Download,
            file_name,
            remote_path,
            bytes_transferred: if result.is_ok() { last_total } else { 0 },
            total_bytes: last_total,
            done: true,
            error: result.as_ref().err().map(ToString::to_string),
        },
    );

    result?;
    Ok(dest.display().to_string())
}

#[tauri::command]
pub fn sftp_cancel_transfer(sessions: State<'_, SessionManagerState>, transfer_id: String) -> bool {
    sessions.0.cancel_transfer(&transfer_id)
}

#[tauri::command]
pub fn sftp_cancel_session_transfers(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
) -> usize {
    sessions.0.cancel_session_transfers(&session_id)
}

#[tauri::command]
pub async fn sftp_create_dir(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    path: String,
) -> AppResult<()> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    client.create_dir(&path).await
}

#[tauri::command]
pub async fn sftp_create_file(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    path: String,
) -> AppResult<()> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    client.create_file(&path).await
}

#[tauri::command]
pub async fn sftp_rename(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    old_path: String,
    new_path: String,
) -> AppResult<()> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    client.rename(&old_path, &new_path).await
}

#[tauri::command]
pub async fn sftp_delete(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    path: String,
    is_dir: bool,
) -> AppResult<()> {
    let client = sessions.0.get_sftp_client(&session_id)?;
    client.delete(&path, is_dir).await
}
