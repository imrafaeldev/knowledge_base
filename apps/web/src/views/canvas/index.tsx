// Canvas: galeria, leitor e comparação (uma tela só, `canvas[/<id>]`), mais o documento encaixado.
import { href, navigate, useUrlParam } from "../../router";
import { CanvasGallery } from "./CanvasGallery";
import { CanvasReaderView } from "./CanvasReader";
import { CompareInvalid, CompareView } from "./Diff";

export { CanvasDocument } from "./Embedded";

export function CanvasScreen({ project, id }: { project: string; id?: string }) {
  const [compare] = useUrlParam("comparar");
  if (compare) {
    const [a, b] = compare.split(",");
    const back = () => navigate(href(project, "canvas", a && a === id ? id : undefined));
    return (
      <div className="pagina canvas-pagina">
        {a && b ? <CompareView key={compare} project={project} a={a} b={b} back={back} /> : <CompareInvalid />}
      </div>
    );
  }
  return id ? <CanvasReaderView key={id} project={project} id={id} /> : <CanvasGallery project={project} />;
}

