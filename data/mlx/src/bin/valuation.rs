fn main() {
    let a = mlx_rs::Array::from_slice(&[1.0f32, 2.0, 3.0], &[3]);
    let b = mlx_rs::ops::multiply(&a, &a).unwrap();
    b.eval().unwrap();
    println!("mlx: {:?}", b.as_slice::<f32>());
}
