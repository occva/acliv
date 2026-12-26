
import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'

if (navigator.platform.toLowerCase().includes('mac')) {
    document.documentElement.dataset.platform = 'macos'
}

const app = mount(App, {
    target: document.getElementById('app')!,
})

export default app
