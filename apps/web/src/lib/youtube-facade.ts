// Swaps a `.yt-facade` link for the privacy-enhanced player on click, so nothing
// is requested from YouTube before the visitor asks for the video (D-20).
const VIDEO_ID = /^[\w-]{6,20}$/;

function onClick(event: MouseEvent) {
	// A click that asks the browser for a new tab or window, or any button but
	// the primary one, keeps its link's meaning.
	if (
		event.defaultPrevented ||
		event.button !== 0 ||
		event.ctrlKey ||
		event.metaKey ||
		event.shiftKey ||
		event.altKey
	) {
		return;
	}
	const target = event.target;
	if (!(target instanceof Element)) {
		return;
	}
	const facade = target.closest<HTMLAnchorElement>("a.yt-facade");
	const id = facade?.dataset.videoId;
	if (!facade || !id || !VIDEO_ID.test(id)) {
		return;
	}
	event.preventDefault();
	const frame = document.createElement("iframe");
	frame.src = `https://www.youtube-nocookie.com/embed/${id}?autoplay=1`;
	frame.title = "Video YouTube";
	frame.allow = "autoplay; encrypted-media; picture-in-picture; fullscreen";
	frame.allowFullscreen = true;
	frame.referrerPolicy = "strict-origin-when-cross-origin";
	frame.className = "yt-frame";
	// Keyboard users pressed the link, so the player takes over its focus.
	frame.tabIndex = 0;
	facade.replaceWith(frame);
	frame.focus();
}

let installed = false;

export function installYoutubeFacade() {
	if (installed || typeof document === "undefined") {
		return;
	}
	installed = true;
	document.addEventListener("click", onClick);
}
