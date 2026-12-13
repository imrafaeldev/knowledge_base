//! Metric catalog and measurements of a project.

use kg_core::measurements::{self, Metric, NewMeasurement, Query, Recorded, Report};

use crate::{Kg, Result, WriteMeta, store_error};

impl Kg {
    /// The metric catalog, in declaration order.
    pub async fn metrics(&self, project: &str) -> Result<Vec<Metric>> {
        measurements::catalog(&self.schema(project).await?)
    }

    /// Declares a metric and returns the whole catalog.
    pub async fn add_metric(&self, project: &str, metric: Metric) -> Result<Vec<Metric>> {
        let mut schema = self.schema(project).await?;
        let metrics = measurements::add_metric(&mut schema, metric)?;
        self.store
            .put_schema(project, &schema)
            .await
            .map_err(store_error)?;
        Ok(metrics)
    }

    /// Records or corrects a measurement without reviewing the node that carries it.
    pub async fn measure(
        &self,
        project: &str,
        input: NewMeasurement,
        meta: &WriteMeta,
    ) -> Result<Recorded> {
        self.write(project, meta, false, |g, ctx| {
            measurements::record(g, input.clone(), ctx)
        })
        .await
    }

    /// Series of one metric over the whole graph.
    pub async fn measurements(&self, project: &str, query: &Query) -> Result<Report> {
        let (graph, _) = self.evidence_graph(project).await?;
        measurements::query(&graph, &self.schema(project).await?, query)
    }
}
