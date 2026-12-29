package org.arbiterx.axtable;

import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.ViewTreeObserver;

import org.libsdl.app.SDLActivity;

/*
The client's activity: SDL's own, which keeps Android's splash screen up until the client has
drawn its first frame (the loading screen). Without it, the screen goes black between the
splash and that frame while the native library loads. The client sends FIRST_FRAME through
SDL_SendAndroidMessage once its first frame is on screen (desktop.rs, show_loading).
*/
public class AxTableActivity extends SDLActivity {
	/* The message the client sends once its first frame is on screen. */
	private static final int FIRST_FRAME = COMMAND_USER;
	/* Longest wait for that frame: the splash never stays longer than this. */
	private static final long LONGEST_WAIT_MS = 4000;

	/* The client has drawn its first frame (or the wait ran out). */
	private volatile boolean fReady = false;

	/*
	Holds the window's drawing (and so the splash) until the client is ready. SDL's surface is
	still made meanwhile: SurfaceView updates it in its own listener.
	*/
	@Override
	protected void onCreate(Bundle inSavedInstanceState) {
		super.onCreate(inSavedInstanceState);
		if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
			return;
		}
		final View vContent = findViewById(android.R.id.content); // the window's content
		if (vContent == null) {
			return;
		}
		vContent.getViewTreeObserver().addOnPreDrawListener(new ViewTreeObserver.OnPreDrawListener() {
			@Override
			public boolean onPreDraw() {
				if (!fReady) {
					return false;
				}
				vContent.getViewTreeObserver().removeOnPreDrawListener(this);
				return true;
			}
		});
		vContent.postDelayed(new Runnable() {
			@Override
			public void run() {
				release(vContent);
			}
		}, LONGEST_WAIT_MS);
	}

	/*
	The client's own messages: FIRST_FRAME lets the window draw, which ends the splash.
	*/
	@Override
	protected boolean onUnhandledMessage(int inCommand, Object inParam) {
		if (inCommand == FIRST_FRAME) {
			release(findViewById(android.R.id.content));
			return true;
		}
		return super.onUnhandledMessage(inCommand, inParam);
	}

	/*
	Lets the window draw again (the splash then goes).
	*/
	private void release(View inContent) {
		fReady = true;
		if (inContent != null) {
			inContent.invalidate();
		}
	}
}
