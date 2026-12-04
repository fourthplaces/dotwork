export type HomeProjectCard = {
  id: string;
  title: string;
  collectionTitle: string;
  previewUrl: string | null;
  isSketchPreview?: boolean;
  engineBadge?: string;
};

export function HomeLibrary(props: {
  projects: HomeProjectCard[];
  onOpenProject: (id: string) => void;
  onNewProject: () => void;
}) {
  return (
    <div className="dw-home">
      <div className="dw-home-head">
        <h1 className="dw-home-title">Dotwork</h1>
        <button type="button" className="dw-pill-btn dw-pill-btn--primary" onClick={props.onNewProject}>
          + New
        </button>
      </div>

      <div className="dw-home-grid" data-testid="home-grid">
        {props.projects.map((p) => (
          <button
            key={p.id}
            type="button"
            className="dw-project-card"
            data-project-id={p.id}
            onClick={() => props.onOpenProject(p.id)}
          >
            <div className={`dw-project-card-media${p.isSketchPreview ? ' dw-project-card-media--sketch' : ''}`}>
              {p.previewUrl ? (
                <img src={p.previewUrl} alt={p.title} loading="lazy" />
              ) : (
                <span className="dw-project-card-placeholder" aria-hidden="true" />
              )}
              {p.engineBadge ? (
                <span className="dw-project-card-badge">{p.engineBadge}</span>
              ) : null}
            </div>
            <div className="dw-project-card-body">
              <span className="dw-project-card-title">{p.title}</span>
              <span className="dw-project-card-sub">{p.collectionTitle}</span>
            </div>
          </button>
        ))}
      </div>
    </div>
  );
}
