#ifndef RUNNER_WINDOW_PLACE_H_
#define RUNNER_WINDOW_PLACE_H_

#include <windows.h>

// Where the window was, kept in window.txt beside the settings.

// Notes down where |window| is now. Does nothing while it is hidden.
void SaveWindowPlace(HWND window);

// Puts the still hidden |window| where it was last. Leaves it alone if nothing
// was noted or the screens have changed so that it no longer fits. Returns the
// command to show it with: SW_SHOWMAXIMIZED or SW_SHOWNORMAL.
int RestoreWindowPlace(HWND window);

#endif  // RUNNER_WINDOW_PLACE_H_
