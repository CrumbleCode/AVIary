import logo from './assets/brand/logo-1200.png'

// Placeholder start screen until the welcome wizard lands (M3).
export default function App() {
  return (
    <main
      style={{
        display: 'grid',
        placeItems: 'center',
        height: '100%',
        padding: 'calc(var(--space) * 4)',
        textAlign: 'center',
      }}
    >
      <div>
        <img src={logo} alt="AVIary" style={{ width: 'min(560px, 80vw)', height: 'auto' }} />
        <p style={{ color: 'var(--text-muted)' }}>
          Mods for your game, in one click.
        </p>
        <button type="button" className="btn-primary">
          Get started
        </button>
      </div>
    </main>
  )
}
