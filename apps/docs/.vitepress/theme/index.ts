import DefaultTheme from 'vitepress/theme';
import type { Theme } from 'vitepress';
import Icon from './components/Icon.vue';
import Flow from './components/Flow.vue';
import Pipeline from './components/Pipeline.vue';
import './style.css';

export default {
  extends: DefaultTheme,
  enhanceApp({ app }) {
    app.component('Icon', Icon);
    app.component('Flow', Flow);
    app.component('Pipeline', Pipeline);
  },
} satisfies Theme;
