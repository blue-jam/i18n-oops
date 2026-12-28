//! Limits how much one GraphQL request can ask for at its root, where aliases would otherwise
//! repeat a database query many times within the complexity limit.

use std::sync::Arc;

use async_graphql::{
    ServerError, ServerResult, Variables, async_trait,
    extensions::{Extension, ExtensionContext, ExtensionFactory, NextParseQuery},
    parser::types::{ExecutableDocument, OperationDefinition, Selection},
};

const MAX_ROOT_FIELDS: usize = 5;
/// The post list costs far more than the other reads, above all in popularity order.
const MAX_ROOT_POST_LISTS: usize = 1;
/// Bounds the walk, since fragments that spread each other repeatedly grow it exponentially.
const MAX_ROOT_SELECTIONS: usize = 32;

fn within_limits(document: &ExecutableDocument, operation: &OperationDefinition) -> bool {
    let (mut selections, mut fields, mut post_lists) = (0, 0, 0);
    let mut sets = vec![&operation.selection_set.node];
    while let Some(set) = sets.pop() {
        for selection in &set.items {
            selections += 1;
            if selections > MAX_ROOT_SELECTIONS {
                return false;
            }
            match &selection.node {
                Selection::Field(field) => {
                    fields += 1;
                    post_lists += usize::from(field.node.name.node == "posts");
                }
                Selection::FragmentSpread(spread) => {
                    if let Some(fragment) = document.fragments.get(&spread.node.fragment_name.node)
                    {
                        sets.push(&fragment.node.selection_set.node);
                    }
                }
                Selection::InlineFragment(fragment) => {
                    sets.push(&fragment.node.selection_set.node);
                }
            }
        }
    }
    fields <= MAX_ROOT_FIELDS && post_lists <= MAX_ROOT_POST_LISTS
}

pub struct RootLimit;

impl ExtensionFactory for RootLimit {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(Self)
    }
}

#[async_trait::async_trait]
impl Extension for RootLimit {
    async fn parse_query(
        &self,
        ctx: &ExtensionContext<'_>,
        query: &str,
        variables: &Variables,
        next: NextParseQuery<'_>,
    ) -> ServerResult<ExecutableDocument> {
        let document = next.run(ctx, query, variables).await?;
        if document
            .operations
            .iter()
            .all(|(_, operation)| within_limits(&document, &operation.node))
        {
            Ok(document)
        } else {
            Err(ServerError::new("query_too_broad", None))
        }
    }
}
