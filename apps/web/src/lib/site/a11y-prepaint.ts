// The accessibility settings' storage key and values, and the script that
// applies them before the first paint. Inlined first in <head> with the CSP
// nonce (D-36); it mirrors readA11y and applyA11y in ./a11y.

export const A11Y_STORAGE_KEY = "a11y";
export const A11Y_SIZES = ["87.5%", "112.5%", "125%"] as const;
export const A11Y_FLAGS = [
	"contrast",
	"solid",
	"underline",
	"spacing",
] as const;

export const A11Y_PREPAINT = `try{var s=JSON.parse(localStorage.getItem("${A11Y_STORAGE_KEY}")||"{}")||{},h=document.documentElement;if(${JSON.stringify(A11Y_SIZES)}.indexOf(s.size)>=0)h.style.fontSize=s.size;${JSON.stringify(A11Y_FLAGS)}.forEach(function(k){if(s[k]===true)h.classList.toggle("a11y-"+k,true)})}catch(e){}`;
