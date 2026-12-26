(text, direction) => {
  const marks = () => Array.from(document.querySelectorAll("mark[data-find]"));
  if (direction === 0 || window.__findText !== text) {
    for (const mark of marks()) {
      const parent = mark.parentNode;
      parent.replaceChild(document.createTextNode(mark.textContent), mark);
      parent.normalize();
    }
    window.__findText = text;
    window.__findAt = 0;
    const needle = text.toLowerCase();
    if (needle && document.body) {
      const nodes = [];
      const skip = ["SCRIPT", "STYLE", "NOSCRIPT", "TEXTAREA", "SELECT"];
      const walk = node => {
        if (node.nodeType === 3) {
          if (node.data.toLowerCase().includes(needle)) nodes.push(node);
        } else if (node.nodeType === 1 && !skip.includes(node.tagName)) {
          for (const child of node.childNodes) walk(child);
        }
      };
      walk(document.body);
      let count = 0;
      for (let node of nodes) {
        while (node && count < 1000) {
          const at = node.data.toLowerCase().indexOf(needle);
          if (at < 0) break;
          const found = node.splitText(at);
          node = found.splitText(needle.length);
          const mark = document.createElement("mark");
          mark.setAttribute("data-find", "");
          found.parentNode.insertBefore(mark, found);
          mark.appendChild(found);
          count++;
        }
      }
    }
  } else {
    window.__findAt += direction;
  }
  const all = marks();
  if (!text) return "";
  if (!all.length) return "0/0";
  const at = ((window.__findAt % all.length) + all.length) % all.length;
  all.forEach((mark, i) => { mark.style.background = i === at ? "#ff9632" : "#ffe14d"; });
  all[at].scrollIntoView({block: "center"});
  return (at + 1) + "/" + all.length;
}
