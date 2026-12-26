// Google search reserves room for its side strip inside a CSS container query, which
// the engine does not evaluate, so the strip covers the results. Make the room here.
(() => {
    const strip = document.elementFromPoint(10, innerHeight / 2);
    let element = strip;
    while (element && getComputedStyle(element).position !== "fixed") element = element.parentElement;
    if (!element || element.getBoundingClientRect().width > 100) return;
    document.body.style.boxSizing = "border-box";
    document.body.style.paddingLeft = element.getBoundingClientRect().width + "px";
})()
