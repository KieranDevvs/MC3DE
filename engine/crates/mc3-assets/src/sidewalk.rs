//! The pedestrian sidewalk graph `city/<city>/<city>.graph` (roadgraph.md, peds.md): a text file of
//! `MinExtents` / `MaxExtents`, then `Graphs n { Graph <name> { VertexArray n { x y z … } NormalArray n { x y z w … }
//! GraphNodeArray n { GraphNode i { Vertices n { … } Connections n { … } Normal i Type <sidewalk|corner|alcove|wall> } … }
//! ConnectionArray n { Connection i { Vertex1 a Vertex2 b [GraphNode j] } … } NodeUserDataArray n { UserData i { f } … } } }`.
//! A node is a polygon over the vertices; a connection is one of its edges, shared with the neighbour node it names
//! (absent on an open edge). The game's reader is not located (its keyword strings at 0x6672C4.. have no direct
//! references); the semantics beyond the grammar belong with the pedestrians (AI-05).

use anyhow::{bail, Context, Result};
use glam::{Vec3, Vec4};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeType {
    Sidewalk,
    Corner,
    Alcove,
    Wall,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphNode {
    pub vertices: Vec<u32>,
    pub connections: Vec<u32>,
    pub normal: u32,
    pub kind: NodeType,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub vertex1: u32,
    pub vertex2: u32,
    /// The neighbouring node across this edge.
    pub node: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SidewalkGraph {
    pub name: String,
    pub vertices: Vec<Vec3>,
    pub normals: Vec<Vec4>,
    pub nodes: Vec<GraphNode>,
    pub connections: Vec<Connection>,
    /// One value per node (`NodeUserDataArray`).
    pub user_data: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SidewalkFile {
    pub min: Vec3,
    pub max: Vec3,
    pub graphs: Vec<SidewalkGraph>,
}

struct Tokens<'a> {
    it: std::iter::Peekable<std::str::SplitWhitespace<'a>>,
}

impl<'a> Tokens<'a> {
    fn next(&mut self) -> Result<&'a str> {
        self.it.next().context("unexpected end of the graph file")
    }
    fn expect(&mut self, word: &str) -> Result<()> {
        let t = self.next()?;
        if t != word {
            bail!("expected `{word}`, found `{t}`");
        }
        Ok(())
    }
    fn f32(&mut self) -> Result<f32> {
        let t = self.next()?;
        t.parse().with_context(|| format!("bad number `{t}`"))
    }
    fn u32(&mut self) -> Result<u32> {
        let t = self.next()?;
        t.parse().with_context(|| format!("bad integer `{t}`"))
    }
    fn vec3(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    fn peek(&mut self) -> Option<&'a str> {
        self.it.peek().copied()
    }
}

impl SidewalkFile {
    pub fn parse(text: &str) -> Result<SidewalkFile> {
        let mut t = Tokens { it: text.split_whitespace().peekable() };
        t.expect("MinExtents")?;
        let min = t.vec3()?;
        t.expect("MaxExtents")?;
        let max = t.vec3()?;
        t.expect("Graphs")?;
        let count = t.u32()?;
        t.expect("{")?;
        let mut graphs = Vec::new();
        for _ in 0..count {
            graphs.push(parse_graph(&mut t)?);
        }
        t.expect("}")?;
        Ok(SidewalkFile { min, max, graphs })
    }
}

fn parse_graph(t: &mut Tokens) -> Result<SidewalkGraph> {
    t.expect("Graph")?;
    let name = t.next()?.to_owned();
    t.expect("{")?;
    let mut g = SidewalkGraph { name, vertices: Vec::new(), normals: Vec::new(), nodes: Vec::new(), connections: Vec::new(), user_data: Vec::new() };
    while let Some(word) = t.peek() {
        if word == "}" {
            t.next()?;
            return Ok(g);
        }
        let word = t.next()?;
        let n = t.u32()?;
        t.expect("{")?;
        match word {
            "VertexArray" => {
                for _ in 0..n {
                    g.vertices.push(t.vec3()?);
                }
            }
            "NormalArray" => {
                for _ in 0..n {
                    g.normals.push(Vec4::new(t.f32()?, t.f32()?, t.f32()?, t.f32()?));
                }
            }
            "GraphNodeArray" => {
                for _ in 0..n {
                    t.expect("GraphNode")?;
                    t.u32()?;
                    t.expect("{")?;
                    let mut node = GraphNode { vertices: Vec::new(), connections: Vec::new(), normal: 0, kind: NodeType::Sidewalk };
                    loop {
                        match t.next()? {
                            "}" => break,
                            "Vertices" => node.vertices = list(t)?,
                            "Connections" => node.connections = list(t)?,
                            "Normal" => node.normal = t.u32()?,
                            "Type" => {
                                node.kind = match t.next()? {
                                    "sidewalk" => NodeType::Sidewalk,
                                    "corner" => NodeType::Corner,
                                    "alcove" => NodeType::Alcove,
                                    "wall" => NodeType::Wall,
                                    other => bail!("unknown node type `{other}`"),
                                }
                            }
                            other => bail!("unknown node field `{other}`"),
                        }
                    }
                    g.nodes.push(node);
                }
            }
            "ConnectionArray" => {
                for _ in 0..n {
                    t.expect("Connection")?;
                    t.u32()?;
                    t.expect("{")?;
                    let mut c = Connection { vertex1: 0, vertex2: 0, node: None };
                    loop {
                        match t.next()? {
                            "}" => break,
                            "Vertex1" => c.vertex1 = t.u32()?,
                            "Vertex2" => c.vertex2 = t.u32()?,
                            "GraphNode" => c.node = Some(t.u32()?),
                            other => bail!("unknown connection field `{other}`"),
                        }
                    }
                    g.connections.push(c);
                }
            }
            "NodeUserDataArray" => {
                for _ in 0..n {
                    t.expect("UserData")?;
                    t.u32()?;
                    t.expect("{")?;
                    g.user_data.push(t.f32()?);
                    t.expect("}")?;
                }
            }
            other => bail!("unknown graph block `{other}`"),
        }
        t.expect("}")?;
    }
    bail!("unterminated graph")
}

fn list(t: &mut Tokens) -> Result<Vec<u32>> {
    let n = t.u32()?;
    t.expect("{")?;
    let v = (0..n).map(|_| t.u32()).collect::<Result<Vec<_>>>()?;
    t.expect("}")?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All four cities' sidewalk graphs parse, and every index stays in range.
    #[test]
    fn all_city_sidewalk_graphs_parse() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city");
        let mut found = 0;
        for city in ["atlanta", "detroit", "sd", "tokyo"] {
            let Ok(text) = crate::overlay::read_to_string(root.join(city).join(format!("{city}.graph"))) else { continue };
            let f = SidewalkFile::parse(&text).unwrap_or_else(|e| panic!("{city}: {e:#}"));
            for g in &f.graphs {
                assert_eq!(g.user_data.len(), g.nodes.len(), "{city}");
                for n in &g.nodes {
                    assert!(n.vertices.iter().all(|&v| (v as usize) < g.vertices.len()), "{city}");
                    assert!(n.connections.iter().all(|&c| (c as usize) < g.connections.len()), "{city}");
                    assert!((n.normal as usize) < g.normals.len(), "{city}");
                }
                for c in &g.connections {
                    assert!((c.vertex1 as usize) < g.vertices.len() && (c.vertex2 as usize) < g.vertices.len(), "{city}");
                    assert!(c.node.is_none_or(|n| (n as usize) < g.nodes.len()), "{city}");
                }
            }
            found += 1;
        }
        if found > 0 {
            assert_eq!(found, 4);
        }
    }
}
