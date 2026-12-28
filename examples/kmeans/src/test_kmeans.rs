use super::*;

fn array(values: &[f64]) -> ImpArray<f64> {
    ImpArray::new(vec![values.len() / 2, 2], values.to_vec())
}

#[test]
fn test_kmeans_reassigns_points_and_computes_means() {
    let points = array(&[0.0, 0.0, 0.2, 0.0, 0.8, 0.8, 0.9, 0.9]);
    let initial = array(&[0.0, 0.0, 0.2, 0.0]);
    let (labels, centers, converged) = kmeans(points, initial, 100).unwrap();

    assert!(converged);
    assert_eq!(labels.data(), &[0, 0, 1, 1]);
    for (actual, expected) in centers.data().iter().zip([0.1, 0.0, 0.85, 0.85]) {
        assert!((actual - expected).abs() < 1e-12);
    }
}

#[test]
fn test_ties_empty_clusters_and_iteration_limit() {
    let points = array(&[0.0, 0.0, 0.0, 0.0]);
    let centers = array(&[0.0, 0.0, 0.0, 0.0]);
    let (labels, means, converged) = kmeans(points.clone(), centers.clone(), 100).unwrap();

    assert!(converged);
    assert_eq!(labels.data(), &[0, 0]);
    assert_eq!(means.data(), &[0.0, 0.0, 0.0, 0.0]);

    let means = super::means(
        array(&[0.0, 0.0, 0.5, 0.0]),
        ImpArray::vec(vec![0, 0]),
        array(&[0.0, 0.0, 0.9, 0.9]),
    )
    .unwrap();

    assert_eq!(means.data(), &[0.25, 0.0, 0.9, 0.9]);

    let (_, _, converged) = kmeans(points, centers, 0).unwrap();

    assert!(!converged);
    assert_eq!(nearest(0.5, 0.0, array(&[0.0, 0.0, 1.0, 0.0])).unwrap(), 0);
}

#[test]
fn test_read_points() {
    let points = array(&[0.2, 0.3, 0.7, 0.8]);
    let bytes = postcard::to_stdvec(&points).unwrap();

    assert_eq!(read_points(&bytes).unwrap().data(), points.data());

    for invalid in [
        postcard::to_stdvec(&ImpArray::<f64>::new(vec![0, 2], vec![])).unwrap(),
        postcard::to_stdvec(&ImpArray::vec(vec![0.2f64, 0.3])).unwrap(),
        postcard::to_stdvec(&array(&[1.0, 0.5])).unwrap(),
        postcard::to_stdvec(&array(&[f64::NAN, 0.5])).unwrap(),
        [bytes.clone(), vec![0]].concat(),
        vec![255],
    ] {
        assert!(read_points(&invalid).is_err());
    }
}
