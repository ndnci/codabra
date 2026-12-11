import DefaultTheme from 'vitepress/theme';
import type { Theme } from 'vitepress';
import { h } from 'vue';
import HeroActions from './components/HeroActions.vue';
import Icon from './components/Icon.vue';
import Flow from './components/Flow.vue';
import Pipeline from './components/Pipeline.vue';
import './style.css';

export default {
  extends: DefaultTheme,
  Layout: () => h(DefaultTheme.Layout, null, { 'home-hero-actions-after': () => h(HeroActions) }),
  enhanceApp({ app }) {
    app.component('Icon', Icon);
    app.component('Flow', Flow);
    app.component('Pipeline', Pipeline);
  },
} satisfies Theme;
