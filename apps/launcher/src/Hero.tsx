// The Vox page's hero picture: a blocky dusk landscape drawn in CSS (launcher.css, .vox-hero): stars,
// a pixel moon, layered dark-blue block hills, a grass strip and a few block trees. It is
// decoration only, so it is hidden from screen readers.

export function Hero() {
  return (
    <div className="vox-hero" aria-hidden="true">
      <div className="vox-hero-stars" />
      <div className="vox-hero-moon" />
      <div className="vox-hero-hills vox-hero-hills-far" />
      <div className="vox-hero-hills vox-hero-hills-near" />
      <div className="vox-hero-grass" />
      {[8, 21, 63, 78, 91].map((left, i) => (
        <div key={left} className="vox-hero-tree" style={{ left: `${left}%`, transform: `scale(${i % 2 === 0 ? 1 : 0.75})` }}>
          <i className="leaf-top" />
          <i className="leaf" />
          <i className="trunk" />
        </div>
      ))}
    </div>
  );
}
