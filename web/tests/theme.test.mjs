import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const www = (name) => new URL(`../www/${name}`, import.meta.url);
const source = readFileSync(www('main.js'), 'utf8');
const page = readFileSync(www('index.html'), 'utf8');

// The page's THEMES and themeToShow, as main.js has them.
const themes = source.match(/^const THEMES = .*;$/m)[0];
const start = source.indexOf('function themeToShow(');
const { THEMES, themeToShow } = vm.runInNewContext(
  `${themes}\n${source.slice(start, source.indexOf('\n}\n', start) + 3)}\n({ THEMES, themeToShow })`,
);

test("the address's theme wins over the remembered one, and the tab's pick over both", () => {
  assert.equal(themeToShow(null, null, 'default'), 'default');
  assert.equal(themeToShow(null, null, 'tv'), 'tv');
  assert.equal(themeToShow(null, 'tv', 'default'), 'tv');
  assert.equal(themeToShow(null, 'default', 'tv'), 'default');
  assert.equal(themeToShow('default', 'tv', 'tv'), 'default');
});

test('an unknown theme gives the default, whatever the browser remembers', () => {
  assert.equal(themeToShow(null, 'vt100', 'tv'), 'default');
  assert.equal(themeToShow(null, '', 'tv'), 'default');
  assert.equal(themeToShow(null, null, 'removed-later'), 'default');
});

test('the dialog offers each theme, and its files are there', () => {
  const offered = [...page.matchAll(/name="theme" value="([^"]+)"/g)].map((match) => match[1]);
  assert.deepEqual(offered, [...THEMES.keys()]);
  for (const sheet of THEMES.values()) {
    if (sheet) {
      const css = readFileSync(www(sheet), 'utf8');
      for (const [, url] of css.matchAll(/url\("(?!data:)([^"]+)"\)/g)) {
        assert.ok(existsSync(www(url)), url);
      }
    }
  }
});

test("each item of the menu presses a button of the page", () => {
  const pressed = [...page.matchAll(/data-for="([^"]+)"/g)].map((match) => match[1]);
  assert.ok(pressed.length);
  for (const id of pressed) {
    assert.ok(page.includes(`id="${id}"`), id);
  }
  // Every button of the bar's list is in the menu, or stays beside it.
  const bar = page.slice(page.indexOf('<nav class="actions"'), page.indexOf('</nav>'));
  const listed = [...bar.matchAll(/<button type="button" id="([^"]+)"/g)].map((match) => match[1]);
  assert.deepEqual(listed.filter((id) => !pressed.includes(id)), ['touch-toggle', 'keyboard-toggle']);
});

test('the default loads no theme and no font', () => {
  assert.equal(THEMES.get('default'), null);
  assert.doesNotMatch(page, /theme-tv|\.woff/);
  assert.doesNotMatch(readFileSync(www('style.css'), 'utf8'), /@import|@font-face|theme-tv/);
});
