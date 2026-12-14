// The address of the page's largest icon, or the site's /favicon.ico when it names none.
(() => {
  const side = (link) =>
    Math.max(0, ...[...link.sizes].map((size) => parseInt(size, 10) || 0));
  const links = [...document.querySelectorAll('link[rel~="icon" i]')].filter((link) => link.href);
  links.sort((first, second) => side(second) - side(first));
  return links.length > 0 ? links[0].href : new URL("/favicon.ico", location.href).href;
})()
