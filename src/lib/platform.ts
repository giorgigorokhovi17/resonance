const userAgent = navigator.userAgent;

// An iPad can request the desktop user agent while still running the mobile app.
const isIos = /iPhone|iPad|iPod/i.test(userAgent) || (/Macintosh/i.test(userAgent) && navigator.maxTouchPoints > 1);

/** Use the phone layout in the Android and iOS WebViews. */
export const isMobile = /Android/i.test(userAgent) || isIos;
