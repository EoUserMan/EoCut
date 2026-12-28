package com.eouser.eocut;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class EoCutActivity extends NativeActivity {
    private static final int REQUEST_MEDIA = 4107;
    private final ExecutorService importExecutor = Executors.newSingleThreadExecutor();

    public void requestMediaPicker() {
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {
                "video/*", "image/*", "audio/*"
            });
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivityForResult(intent, REQUEST_MEDIA);
        });
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_MEDIA) {
            return;
        }
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            nativeOnMediaError("Nenhum arquivo foi selecionado.");
            return;
        }
        copySelectedFile(data.getData());
    }

    private void copySelectedFile(Uri uri) {
        importExecutor.execute(() -> {
            String displayName = queryDisplayName(uri);
            String mimeType = getContentResolver().getType(uri);
            if (mimeType == null) {
                mimeType = "application/octet-stream";
            }

            String extension = extensionFor(displayName, mimeType);
            File importDirectory = new File(getFilesDir(), "imports");
            if (!importDirectory.exists() && !importDirectory.mkdirs()) {
                nativeOnMediaError("Não foi possível criar a pasta de importações.");
                return;
            }

            File destination = new File(importDirectory, UUID.randomUUID().toString() + extension);
            try (InputStream input = getContentResolver().openInputStream(uri);
                 FileOutputStream output = new FileOutputStream(destination)) {
                if (input == null) {
                    throw new IllegalStateException("O Android não conseguiu abrir o arquivo.");
                }
                byte[] buffer = new byte[64 * 1024];
                int count;
                while ((count = input.read(buffer)) != -1) {
                    output.write(buffer, 0, count);
                }
                output.flush();
                nativeOnMediaPicked(destination.getAbsolutePath(), mimeType, displayName);
            } catch (Exception exception) {
                if (destination.exists()) {
                    //noinspection ResultOfMethodCallIgnored
                    destination.delete();
                }
                nativeOnMediaError(exception.getMessage() == null
                    ? "Erro ao copiar o arquivo selecionado."
                    : exception.getMessage());
            }
        });
    }

    private String queryDisplayName(Uri uri) {
        String name = null;
        try (Cursor cursor = getContentResolver().query(uri, null, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (index >= 0) {
                    name = cursor.getString(index);
                }
            }
        } catch (Exception ignored) {
            // A URI may not expose a display name; use a safe fallback below.
        }
        return name == null || name.trim().isEmpty() ? "media-importada" : name;
    }

    private String extensionFor(String name, String mimeType) {
        int dot = name.lastIndexOf('.');
        if (dot >= 0 && dot < name.length() - 1) {
            String candidate = name.substring(dot);
            if (candidate.length() <= 12 && candidate.matches("\\.[A-Za-z0-9]+")) {
                return candidate;
            }
        }
        String extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(mimeType);
        return extension == null ? ".bin" : "." + extension;
    }

    private static native void nativeOnMediaPicked(String absolutePath, String mimeType, String displayName);
    private static native void nativeOnMediaError(String message);

    @Override
    protected void onDestroy() {
        importExecutor.shutdown();
        super.onDestroy();
    }
}
